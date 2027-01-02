#!/usr/bin/env python3
"""Make the spoken narration of the tutorial videos from their caption files.

For each tutorial: one WAV with the exact length of the video, each caption at its own start time, at
about -16 LUFS; the small AAC file for the website (docs/manual/audio); and, when asked, a copy of a
full-size video with the voice attached (the picture is copied, not encoded again).

The voice is Kokoro-82M (Apache-2.0), voice af_heart, speed 0.9, and runs on the processor.
Needs the packages kokoro-onnx, onnxruntime, numpy and soundfile, the two model files, and ffmpeg.

Run:  python docs/manual/tours/voice.py --captions DIR --model FILE --voices FILE --ffmpeg FILE
          --out DIR [--masters DIR --masters-out DIR] [numbers ...]

--captions    the folder with NN.srt
--out         the folder for the WAV files, the spoken texts and the reports
--masters     the folder with the full-size videos; with --masters-out, narrated copies are made

The script does not speed the voice up. A caption whose speech does not end 0.3 seconds before the
next caption starts is an overrun: the script lists it and ends with exit code 1. A title card that
would overrun is spoken line by line, with shorter pauses.

--encode-only   no speech: encode the WAV files of an earlier run again
"""
import argparse
import hashlib
import json
import re
import struct
import subprocess
import sys
from pathlib import Path

TOURS = Path(__file__).resolve().parent
MANUAL = TOURS.parent
VOICE = "af_heart"
SPEED = 0.9
GAP = 0.3  # seconds of silence before the next caption, at least
RATE = 48000
LOUDNESS = "I=-16:TP=-2.5:LRA=11"  # -2.5 leaves room for the peaks that the AAC coding adds
THREADS = 8
PEAK = -1.5  # dB, the highest true peak of a coded file
# The voice ends at 12 kHz. Noise above it makes the AAC peaks too high, sometimes over full scale.
# When a peak is still too high, the next, lower limit of the coder is tried.
CUTOFFS = (12000, 11000, 10000)
PAUSE = 0.4  # seconds between the lines of a title card that is spoken line by line


def video_seconds(path: Path) -> float:
    """The length of an MP4 or M4A file, from its movie header."""
    data = path.read_bytes()
    i = data.index(b"mvhd") + 4
    if data[i] == 1:
        scale, length = struct.unpack(">IQ", data[i + 20:i + 32])
    else:
        scale, length = struct.unpack(">II", data[i + 12:i + 20])
    return length / scale


def stamp(text: str) -> float:
    h, m, s = text.strip().replace(",", ".").split(":")
    return int(h) * 3600 + int(m) * 60 + float(s)


def plain(text: str) -> str:
    """Letters and digits only, to compare a caption with a title card."""
    return re.sub(r"\W+", "", text).lower()


def sentence(line: str) -> str:
    line = line.strip()
    if line.startswith("- "):
        line = line[2:]
    return line if not line or line[-1] in ".?!:" else line + "."


def title_cards(tour: Path) -> dict:
    """The title cards of a tour: the voice reads the title and then each line under it."""
    cards = {}
    for line in tour.read_text(encoding="utf-8").splitlines():
        m = re.match(r'\s*title\s+"([^"]*)"\s+sub="([^"]*)"', line)
        if m:
            parts = [m.group(1), *m.group(2).split("\\n")]
            cards[plain("".join(parts))] = [sentence(p) for p in parts]
    return cards


def substitute(text: str, table: list) -> str:
    for rule in table:
        text = re.sub(rf"(?<!\w){re.escape(rule['text'])}(?!\w)", rule["say"], text)
    return re.sub(r"\.\.(?!\.)", ".", text)


def spoken(lines: list, cards: dict, table: list) -> tuple:
    """The text for the voice and, for a title card, its lines one by one."""
    card = cards.get(plain("".join(lines)))
    if card:
        text = " ".join(card)
    else:
        text = ""
        for line in lines:
            line = line.strip()
            if text and line.startswith("Next:") and text[-1] not in ".?!:":
                text += "."
            text = f"{text} {line}".strip()
        text = sentence(text)
    return substitute(text, table), [substitute(part, table) for part in card or []]


def read_srt(path: Path) -> list:
    content = path.read_text(encoding="utf-8-sig").replace("\r\n", "\n")
    captions = []
    for block in re.split(r"\n\s*\n", content.strip()):
        lines = block.split("\n")
        start, end = [stamp(x) for x in lines[1].split("-->")]
        captions.append((int(lines[0]), start, end, lines[2:]))
    return captions


class Tools:
    def __init__(self, ffmpeg: str):
        self.ffmpeg = ffmpeg

    def run(self, *args) -> str:
        """Run ffmpeg; return what it says on standard error."""
        done = subprocess.run([self.ffmpeg, "-hide_banner", "-nostats", "-y", *map(str, args)],
                              capture_output=True, text=True, encoding="utf-8", errors="replace")
        if done.returncode:
            sys.exit(f"ffmpeg failed: {done.stderr[-2000:]}")
        return done.stderr

    def loudness(self, path: Path) -> tuple:
        log = self.run("-i", path, "-af", "ebur128=peak=true", "-f", "null", "-")
        summary = log[log.rindex("Summary:"):]
        return (float(re.search(r"I:\s+(-?[\d.]+) LUFS", summary).group(1)),
                float(re.search(r"Peak:\s+(-?[\d.]+) dBFS", summary).group(1)))

    def video_md5(self, path: Path) -> tuple:
        """A checksum of the coded picture (equal for a stream copy) and the number of frames."""
        log = self.run("-i", path, "-map", "0:v:0", "-c", "copy", "-f", "framemd5", "-")
        done = subprocess.run([self.ffmpeg, "-v", "error", "-i", str(path), "-map", "0:v:0", "-c", "copy",
                               "-f", "framemd5", "-"], capture_output=True, text=True, check=True)
        packets = [row.rsplit(",", 2)[-2:] for row in done.stdout.splitlines() if not row.startswith("#")]
        codec = re.search(r"Video: (\w+)", log).group(1)
        return codec, len(packets), hashlib.md5(repr(packets).encode()).hexdigest()


def encode(tools: Tools, inputs: list, options: list, target: Path) -> list:
    """Code the sound as AAC; return the loudness and the true peak of the result."""
    for cutoff in CUTOFFS:
        tools.run(*inputs, "-c:a", "aac", "-cutoff", cutoff, *options, target)
        level = tools.loudness(target)
        if level[1] <= PEAK:
            return list(level)
    sys.exit(f"{target.name}: the true peak stays at {level[1]} dB")


def normalise(tools: Tools, samples, rate: int, frames: int, wav: Path) -> None:
    """Two-pass loudness normalisation to a 48 kHz mono WAV of exactly `frames` samples."""
    import numpy as np
    import soundfile as sf

    raw = wav.with_suffix(".raw.wav")
    sf.write(raw, samples, rate, subtype="FLOAT")
    log = tools.run("-i", raw, "-af", f"loudnorm={LOUDNESS}:print_format=json", "-f", "null", "-")
    m = json.loads(log[log.rindex("{"):log.rindex("}") + 1])
    second = (f"loudnorm={LOUDNESS}:measured_I={m['input_i']}:measured_TP={m['input_tp']}"
              f":measured_LRA={m['input_lra']}:measured_thresh={m['input_thresh']}"
              f":offset={m['target_offset']}:linear=true")
    tools.run("-i", raw, "-af", second, "-ar", RATE, "-ac", 1, "-c:a", "pcm_f32le", wav)
    out, _ = sf.read(wav, dtype="float32")
    out = np.pad(out[:frames], (0, max(0, frames - len(out))))
    sf.write(wav, out, RATE, subtype="PCM_16")
    raw.unlink()


def narrate(say, captions: list, cards: dict, table: list, length: float) -> tuple:
    """Speak each caption at its start time; return the track, the spoken texts and the measures."""
    import numpy as np

    track, rate = None, 0
    spares, texts, overruns = [], [], []
    for i, (index, start, _end, lines) in enumerate(captions):
        text, parts = spoken(lines, cards, table)
        audio, rate = say(text)
        limit = captions[i + 1][1] - GAP if i + 1 < len(captions) else length - GAP
        if parts and start + len(audio) / rate > limit:
            segments = [say(part)[0] for part in parts]
            room = limit - start - sum(map(len, segments)) / rate
            pause = np.zeros(int(max(0.0, min(PAUSE, room / (len(segments) - 1))) * rate), dtype=np.float32)
            audio = np.concatenate([x for segment in segments for x in (segment, pause)][:-1])
        spare = limit - (start + len(audio) / rate)
        if spare < 0:
            overruns.append({"caption": index, "start": start, "over": round(-spare, 2), "text": text})
        if track is None:
            track = np.zeros(int(round(length * rate)), dtype=np.float32)
        pos = int(round(start * rate))
        audio = audio[:max(0, len(track) - pos)]
        track[pos:pos + len(audio)] = audio
        spares.append(spare)
        texts.append(f"{index:2d}  {int(start // 60)}:{start % 60:04.1f}  {text}")
    measures = {"captions": len(captions), "overruns": overruns,
                "least_spare_seconds": round(min(spares), 2), "rate": rate}
    return track, texts, measures


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    for name in ("captions", "model", "voices", "ffmpeg", "out"):
        ap.add_argument(f"--{name}", required=True)
    ap.add_argument("--masters")
    ap.add_argument("--masters-out")
    ap.add_argument("--encode-only", action="store_true")
    ap.add_argument("numbers", nargs="*", type=int)
    args = ap.parse_args()

    import numpy as np
    import onnxruntime as ort
    from kokoro_onnx import Kokoro

    options = ort.SessionOptions()
    options.intra_op_num_threads = THREADS
    engine = Kokoro.from_session(
        ort.InferenceSession(args.model, options, providers=["CPUExecutionProvider"]), args.voices)

    def say(text):
        return engine.create(text, voice=VOICE, speed=SPEED, lang="en-us")

    tools = Tools(args.ffmpeg)
    table = json.loads((TOURS / "speech.json").read_text(encoding="utf-8"))["replace"]
    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    (MANUAL / "audio").mkdir(exist_ok=True)
    failed = 0

    for number in args.numbers or range(1, 19):
        video = next((MANUAL / "video").glob(f"{number:02d}-*.mp4"))
        name = video.stem
        master = Path(args.masters) / video.name if args.masters else None
        length = video_seconds(master if master else video)
        wav = out / f"{name}.wav"
        previous = out / f"{name}.report.json"
        if args.encode_only:
            old = json.loads(previous.read_text(encoding="utf-8"))
            speech = {key: old[key] for key in ("captions", "overruns", "least_spare_seconds")}
        else:
            captions = read_srt(Path(args.captions) / f"{number:02d}.srt")
            cards = title_cards(next((TOURS / "08").glob(f"{number:02d}-*.tour")))
            track, texts, speech = narrate(say, captions, cards, table, length)
            normalise(tools, track, speech.pop("rate"), int(round(length * RATE)), wav)
            (out / f"{name}.spoken.txt").write_text("\n".join(texts) + "\n", encoding="utf-8")
        m4a = MANUAL / "audio" / f"{name}.m4a"
        level = encode(tools, ["-i", wav], ["-b:a", "64k", "-ac", 1, "-ar", RATE, "-map_metadata", -1,
                                            "-fflags", "+bitexact", "-movflags", "+faststart"], m4a)
        report = {
            "name": name, "video_seconds": round(length, 3), **speech,
            "audio_seconds": round(video_seconds(m4a), 3), "m4a_bytes": m4a.stat().st_size,
            "wav_lufs_peak": tools.loudness(wav), "m4a_lufs_peak": level,
        }
        if master and args.masters_out:
            target = Path(args.masters_out) / f"{name}-voice.mp4"
            target.parent.mkdir(parents=True, exist_ok=True)
            level = encode(tools, ["-i", master, "-i", wav, "-map", "0:v:0", "-map", "1:a:0", "-c:v", "copy"],
                           ["-b:a", "128k", "-movflags", "+faststart"], target)
            before, after = tools.video_md5(master), tools.video_md5(target)
            report["master"] = {
                "codec": before[0], "frames": before[1], "picture_identical": before == after,
                "seconds": round(video_seconds(master), 3), "narrated_seconds": round(video_seconds(target), 3),
                "lufs_peak": level,
            }
        (out / f"{name}.report.json").write_text(json.dumps(report, indent=1) + "\n", encoding="utf-8")
        failed += len(speech["overruns"])
        print(json.dumps(report), flush=True)

    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
