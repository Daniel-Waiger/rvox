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

# The whole window. The cuts in main() leave out the captions, which are near the top or the bottom of the window.
FULL = (0, 0, 1600, 900)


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
    for n in range(1, 19):
        save(f"video-{n:02d}.jpg", frame(n, 6).resize((1280, 720), Image.LANCZOS))

    save("t01-window.jpg", beside([frame(1, 149.9, (270, 180, 910, 780)), frame(1, 160.0, (270, 180, 910, 780))], ["Window from 1", "Window from 30"]))
    save("t01-cut.jpg", frame(1, 186.3, (150, 60, 1600, 780)))
    save("t01-ortho.png", frame(1, 231.8, (0, 0, 1600, 775)))
    save("t02-tool.png", (lambda a, b: (lambda o: (o.paste(a, (0, 0)), o.paste(b, (0, a.height)), o)[-1])(Image.new("RGB", (a.width, a.height + b.height))))(frame(2, 45.3, (0, 420, 745, 778)), frame(2, 45.3, (0, 876, 745, 900))))
    save("t02-palette.png", frame(2, 75.2, (1240, 30, 1600, 785)))
    save("t02-report.png", frame(2, 110.2, (560, 345, 1040, 555)))
    save("t03-wand.png", frame(3, 100.5, (0, 25, 1600, 775)))
    save("t03-bylabel.png", frame(3, 138.0, (745, 130, 1600, 780)))
    save("t04-box.jpg", beside([frame(4, 53.2, (300, 260, 940, 780)), frame(4, 58.8, (300, 260, 940, 780))], ["All voxels", "Only inside"]))
    save("t04-saved.png", frame(4, 102.4, (540, 350, 1060, 560)))
    save("t05-timeline.png", frame(5, 68.9, (1240, 475, 1600, 735)))
    save("t05-export.png", frame(5, 109.1, (0, 0, 370, 270)))
    save("t06-light.png", frame(6, 69.1, (1120, 90, 1600, 780)))
    save("t07-resolution.png", frame(7, 120.3, (465, 380, 1130, 765)))
    save("t07-warning.png", frame(7, 138.8, (465, 60, 1130, 480)))
    save("t07-steps.png", frame(7, 184.5, (0, 25, 1600, 390)))
    save("t08-threshold.png", frame(8, 97.2, (0, 25, 1600, 660)))
    save("t08-mask.png", frame(8, 67.4, (1175, 90, 1600, 570)))
    save("t08-count.png", frame(8, 165.8, (1175, 200, 1600, 780)))
    save("t09-strokes.png", frame(9, 101.3, (300, 25, 1600, 760)))
    save("t09-hairs.png", beside([frame(9, 144.1, (400, 80, 1040, 760)), frame(9, 164.9, (400, 80, 1040, 760))], ["Before the Hair strokes", "After"]))
    save("t10-mask.png", beside([frame(10, 42.5, (450, 80, 1100, 760)), frame(10, 71.9, (450, 80, 1100, 760))], ["Without a mask", "Inside the mask"]))
    save("t10-groups.png", frame(10, 98.7, (0, 260, 1180, 780)))
    save("t10-classes.png", beside([frame(10, 152.2, (450, 80, 1100, 760)), frame(10, 161.0, (450, 80, 1100, 760))], ["Labels", "After Train now"]))
    save("t11-wipe.png", frame(11, 28.5, (200, 140, 1160, 860)))
    save("t11-uncertainty.png", frame(11, 61.7, (300, 140, 1060, 860)))
    save("t11-check.png", frame(11, 132.1, (1165, 180, 1600, 640)))
    save("t11-grey.png", frame(11, 247.3, (1165, 180, 1600, 350)))
    save("t12-smooth.png", beside([frame(12, 24.4, (330, 260, 850, 700)), frame(12, 66.5, (330, 260, 850, 700))], ["Off", "Smooth the result"]))
    save("t12-changed.png", frame(12, 140.1, (200, 80, 1600, 770)))
    save("t12-cure.png", beside([frame(12, 84.3, (380, 80, 1020, 780)), frame(12, 182.8, (380, 80, 1020, 780))], ["Before", "After 8 strokes"]))
    save("t13-mip.jpg", frame(13, 26.6, (0, 55, 1240, 780)))
    save("t13-particles.jpg", frame(13, 72.0, (0, 80, 1180, 780)))
    save("t13-clip.jpg", frame(13, 115.5, (0, 55, 1600, 780)))
    save("t13-export.png", frame(13, 179.7, (570, 345, 1030, 555)))
    save("t14-count.png", frame(14, 51.8, (1175, 200, 1600, 780)))
    save("t14-small.png", frame(14, 134.0, (420,90,800,390)))
    save("t14-result.jpg", frame(14, 221.0, (0, 80, 1600, 780)))
    save("t15-run.png", frame(15, 50.2, (0, 25, 1180, 640)))
    save("t15-review.png", frame(15, 90.2, (1175, 90, 1600, 780)))
    save("t15-long.png", frame(15, 101.9, (0, 80, 1600, 780)))
    save("t15-missed.jpg", frame(15, 204.0, (0, 80, 1180, 780)))
    save("t16-isosurface.png", frame(16, 50.5, (0, 55, 1600, 780)))
    save("t16-found.png", frame(16, 97.3, (0, 25, 1600, 780)))
    save("t16-count.png", frame(16, 155.8, (1175, 90, 1600, 780)))
    save("t17-warning.png", frame(17, 67.3, (0, 25, 1180, 560)))
    save("t17-compare.png", frame(17, 93.7, (0, 25, 1180, 780)))
    save("t17-pairs.png", frame(17, 224.4, (0, 25, 1180, 780)))
    save("t18-inuse.png", frame(18, 22.9, (520, 280, 1080, 620)))
    save("t18-readonly.png", frame(18, 48.5, (0, 0, 1600, 720)))
    save("t18-whatsnew.png", frame(18, 90.3, (420, 100, 1180, 780)))


if __name__ == "__main__":
    main()
