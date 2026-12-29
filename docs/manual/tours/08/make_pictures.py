"""Make the pictures of chapter 8 (docs/manual/img/08) from the video tutorials.

Each picture is a frame of a video, or two frames side by side, cut to the part
that the text talks about. The posters of the videos are made here too.

Run:  python docs/manual/tours/08/make_pictures.py [folder of the videos]

The default folder is docs/manual/video. The full-quality recordings give
sharper pictures. Needs Pillow, and ffmpeg (the variable FFMPEG, the module
imageio_ffmpeg, or "ffmpeg" on the PATH).
"""
import io
import os
import subprocess
import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

MANUAL = Path(__file__).resolve().parents[2]
IMG = MANUAL / "img" / "08"
VIDEOS = Path(sys.argv[1]) if len(sys.argv) > 1 else MANUAL / "video"
LIMIT = 380_000                  # bytes

# Parts of the 1600 x 900 window: left, top, right, bottom. The cuts leave out the
# captions of the videos, which are near the top or the bottom of the window.
FULL = (0, 0, 1600, 900)
VIEW = (0, 40, 1120, 690)        # 3D view without a project tree
PVIEW = (240, 55, 1120, 740)     # 3D view of a project
SLICE = (240, 55, 742, 745)      # slice image of a project
PANEL = (1130, 30, 1600, 750)    # side panel


def ffmpeg() -> str:
    if os.environ.get("FFMPEG"):
        return os.environ["FFMPEG"]
    try:
        import imageio_ffmpeg
        return imageio_ffmpeg.get_ffmpeg_exe()
    except ImportError:
        return "ffmpeg"


FF = ffmpeg()


def frame(tutorial: int, seconds: float, box=FULL) -> Image.Image:
    video = sorted(VIDEOS.glob(f"{tutorial:02d}-*.mp4"))[0]
    raw = subprocess.run([FF, "-v", "error", "-threads", "2", "-ss", f"{seconds:.2f}", "-i", str(video), "-frames:v", "1",
                          "-f", "image2pipe", "-c:v", "png", "-"], capture_output=True, check=True).stdout
    return Image.open(io.BytesIO(raw)).convert("RGB").crop(box)


def beside(images, labels) -> Image.Image:
    """Pictures side by side, each with a label above it."""
    font = ImageFont.truetype("arial.ttf", 26)
    gap, top = 12, 40
    out = Image.new("RGB", (sum(i.width for i in images) + gap * (len(images) - 1), images[0].height + top), (255, 255, 255))
    draw, x = ImageDraw.Draw(out), 0
    for image, label in zip(images, labels):
        draw.text((x + 4, 5), label, fill=(0, 0, 0), font=font)
        out.paste(image, (x, top))
        x += image.width + gap
    return out


def save(name: str, image: Image.Image) -> None:
    """Write a picture of 1400 pixels width or less, smaller than the limit."""
    if image.width > 1400:
        image = image.resize((1400, round(image.height * 1400 / image.width)), Image.LANCZOS)
    path = IMG / name
    if path.suffix == ".jpg":
        image.save(path, quality=85, optimize=True)
    else:
        image.save(path, optimize=True)
        if path.stat().st_size > LIMIT:
            image.quantize(256, method=Image.MEDIANCUT, dither=Image.NONE).save(path, optimize=True)
    size = path.stat().st_size
    print(f"{name}: {image.width} x {image.height}, {size // 1024} KB{'  TOO LARGE' if size > LIMIT else ''}")


def main() -> None:
    IMG.mkdir(parents=True, exist_ok=True)
    for n in range(1, 14):
        save(f"video-{n:02d}.jpg", frame(n, 6).resize((1280, 720), Image.LANCZOS))

    save("t01-window.jpg", beside([frame(1, 72, VIEW), frame(1, 83, VIEW)], ["Window from 1", "Window from 30"]))
    save("t01-cut.jpg", frame(1, 108, (0, 40, 1600, 690)))
    save("t01-ortho.png", frame(1, 145, (0, 0, 1600, 775)))

    save("t02-wand.jpg", frame(2, 82, (0, 0, 1600, 765)))
    save("t02-bylabel.png", frame(2, 126, (740, 100, 1600, 690)))

    save("t03-turntable.png", frame(3, 24, (0, 690, 1600, 875)))
    save("t03-light.jpg", frame(3, 72, (0, 140, 1120, 690)))
    save("t03-export.png", frame(3, 108, (0, 15, 395, 262)))

    save("t04-enabled.jpg", beside([frame(4, 24, VIEW), frame(4, 30, VIEW)], ["Enabled off", "Enabled on"]))
    save("t04-lighting.png", frame(4, 66, PANEL))

    save("t05-resolution.png", frame(5, 108, (470, 80, 1125, 765)))
    save("t05-warning.png", frame(5, 141, (470, 80, 1125, 500)))
    save("t05-datasets.png", frame(5, 163, (0, 0, 1125, 350)))

    save("t06-strokes.png", frame(6, 87, (240, 30, 1600, 750)))
    save("t06-hairs.jpg", beside([frame(6, 126, SLICE), frame(6, 162, SLICE)], ["Before the Hair strokes", "After"]))
    save("t06-wrong.png", beside([frame(6, 192, SLICE), frame(6, 204, SLICE)], ["One wrong stroke", "After Undo"]))

    save("t07-wipe.png", frame(7, 36, (240, 140, 742, 875)))
    save("t07-uncertainty.png", frame(7, 50, SLICE))
    save("t07-check.png", frame(7, 132, (745, 430, 1180, 790)))
    save("t07-grey.png", frame(7, 234, (240, 280, 1600, 875)))

    save("t08-mip.jpg", frame(8, 34, PVIEW))
    save("t08-particles.jpg", frame(8, 76, PVIEW))
    save("t08-clip.jpg", frame(8, 120, PVIEW))
    save("t08-export.png", frame(8, 152, (578, 340, 1025, 560)))

    save("t09-class.png", frame(9, 25, (1130, 355, 1600, 640)))
    save("t09-count.png", frame(9, 74, (1130, 30, 1600, 768)))
    save("t09-small.png", beside([frame(9, 113, SLICE), frame(9, 143, SLICE)], ["Version 1", "After Train now"]))
    save("t09-result.jpg", frame(9, 180, (240, 55, 1600, 750)))

    save("t10-run.png", frame(10, 45, (0, 0, 1125, 660)))
    save("t10-review.png", frame(10, 79, (1125, 368, 1600, 768)))
    save("t10-clump.png", frame(10, 90, (240, 200, 740, 700)))
    save("t10-missed.jpg", frame(10, 180, PVIEW))

    save("t11-isosurface.png", frame(11, 42, (0, 40, 1120, 740)))
    save("t11-found.png", frame(11, 78, (0, 0, 1600, 755)))
    save("t11-count.png", frame(11, 145, (0, 40, 1600, 750)))

    save("t12-warning.png", frame(12, 63, (240, 40, 1125, 660)))
    save("t12-compare.png", frame(12, 96, (240, 30, 1600, 700)))
    save("t12-pairs.png", frame(12, 204, (240, 55, 1125, 700)))

    save("t13-inuse.png", frame(13, 24, (560, 290, 1070, 620)))
    save("t13-readonly.png", frame(13, 37, (0, 0, 1125, 620)))
    save("t13-whatsnew.png", frame(13, 84, (515, 205, 1080, 710)))


if __name__ == "__main__":
    main()
