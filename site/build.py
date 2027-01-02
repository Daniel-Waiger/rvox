#!/usr/bin/env python3
"""Build the RVox website into `site/_out`.

    python site/build.py            # build
    python site/build.py --check    # build, then check every local link, picture and anchor

The site is static files without a framework:

- `site/template.html`   the frame of every page (header, footer); `{{name}}` marks are filled in.
- `site/pages/*.html`    one hand-written page each: a small head between `---` lines
                         (title, description, area, nav), then the HTML of the page body.
- `site/gen/*.py`        pages that are made from the repository (the manual chapters from
                         `docs/manual/*.md`, the changes from `docs/changes.json`). Each
                         module has `pages(ctx) -> list[Page]`.
- `site/assets/`         stylesheet, script, fonts.

Pictures and videos are not copied into `site/`: the build takes them from `docs/`.
Marks that every page may use: `{{root}}` (the way back to the site root, "" or "../"),
`{{version}}`, `{{download}}`, `{{repo}}`, `{{site_url}}`.
"""
import importlib.util
import os
import re
import shutil
import sys
from dataclasses import dataclass, field
from html import escape
from html.parser import HTMLParser
from pathlib import Path

SITE = Path(__file__).resolve().parent
ROOT = SITE.parent
OUT = SITE / "_out"
REPO = "https://github.com/Daniel-Waiger/rvox"
DOWNLOAD = REPO + "/releases/latest"
SITE_URL = "https://daniel-waiger.github.io/rvox/"

# The header menu: (key, file, words). The key is the `nav` of a page.
NAV = [
    ("3d", "3d-view.html", "3D view"),
    ("slices", "slices.html", "Slices"),
    ("analysis", "analysis.html", "Analysis"),
    ("tutorials", "tutorials.html", "Tutorials"),
    ("manual", "manual/index.html", "Manual"),
    ("changes", "changes.html", "Changes"),
    ("developers", "developers.html", "Developers"),
]

# Folders of the repository that the site shows: (source, place in the site).
COPIES = [
    (ROOT / "docs" / "img", "img"),
    (ROOT / "docs" / "video", "video"),
    (ROOT / "docs" / "manual" / "img", "manual/img"),
    (ROOT / "docs" / "manual" / "video", "manual/video"),
    (ROOT / "docs" / "manual" / "audio", "manual/audio"),
]
COPY_TYPES = {".png", ".jpg", ".jpeg", ".webp", ".mp4", ".m4a", ".svg", ".gif"}


@dataclass
class Page:
    path: str  # place in the site, for example "manual/02-3d-view.html"
    title: str
    body: str
    description: str = ""
    area: str = ""  # colour of the page, a `data-area` of site.css
    nav: str = ""  # key of the header entry that is marked as the current one
    head: str = ""  # extra lines for <head>


@dataclass
class Context:
    version: str
    root: Path = ROOT
    site: Path = SITE
    repo: str = REPO
    download: str = DOWNLOAD
    site_url: str = SITE_URL
    extra: dict = field(default_factory=dict)


def version() -> str:
    """The version that the pages show: the newest published release when the workflow gives
    it in RVOX_SITE_VERSION (the download link goes to that release), else Cargo.toml."""
    published = os.environ.get("RVOX_SITE_VERSION", "").strip().lstrip("v")
    if re.fullmatch(r"\d+\.\d+\.\d+", published):
        return published
    text = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
    found = re.search(r'^version\s*=\s*"([^"]+)"', text, re.M)
    if not found:
        sys.exit("Cargo.toml has no version")
    return found.group(1)


def read_page(path: Path) -> Page:
    """A hand-written page: `---`, lines `key: value`, `---`, then the body."""
    text = path.read_text(encoding="utf-8")
    if not text.startswith("---\n"):
        sys.exit(f"{path}: the page must start with a head between --- lines")
    head, body = text[4:].split("\n---\n", 1)
    keys = {}
    for line in head.splitlines():
        if line.strip():
            key, _, value = line.partition(":")
            keys[key.strip()] = value.strip()
    if "title" not in keys:
        sys.exit(f"{path}: the head has no title")
    place = path.relative_to(SITE / "pages").as_posix()
    return Page(place, keys["title"], body, keys.get("description", ""), keys.get("area", ""), keys.get("nav", ""), keys.get("head", ""))


def generated(ctx: Context) -> list:
    pages = []
    for module_path in sorted((SITE / "gen").glob("*.py")):
        spec = importlib.util.spec_from_file_location(f"rvox_site_{module_path.stem}", module_path)
        module = importlib.util.module_from_spec(spec)
        sys.modules[spec.name] = module
        spec.loader.exec_module(module)
        if hasattr(module, "pages"):
            pages.extend(module.pages(ctx))
    return pages


def fill(text: str, marks: dict) -> str:
    return re.sub(r"\{\{(\w+)\}\}", lambda m: marks.get(m.group(1), m.group(0)), text)


def render(page: Page, template: str, ctx: Context) -> str:
    root = "../" * page.path.count("/")
    nav = "\n".join(
        f'      <a href="{root}{file}"{" aria-current=\"page\"" if key == page.nav else ""}>{escape(words)}</a>' for key, file, words in NAV
    )
    home = page.path == "index.html"
    marks = {
        "root": root,
        "version": ctx.version,
        "download": ctx.download,
        "repo": ctx.repo,
        "site_url": ctx.site_url,
        "area": page.area,
        "nav": nav,
        "head": page.head,
        "description": escape(page.description, quote=True),
        "page_title": escape(page.title if home else f"{page.title} · RVox"),
    }
    marks["head"] = fill(page.head, marks)
    marks["content"] = fill(page.body, marks)
    return fill(template, marks)


def copy_assets():
    shutil.copytree(SITE / "assets", OUT / "assets")
    shutil.copy2(ROOT / "docs" / "img" / "icon.png", OUT / "assets" / "icon.png")
    for source, place in COPIES:
        for f in sorted(source.rglob("*")):
            if f.is_file() and f.suffix.lower() in COPY_TYPES:
                target = OUT / place / f.relative_to(source)
                target.parent.mkdir(parents=True, exist_ok=True)
                shutil.copy2(f, target)
    (OUT / ".nojekyll").write_text("", encoding="utf-8")


class Links(HTMLParser):
    """Collects what a page points at and the ids that it has."""

    def __init__(self):
        super().__init__()
        self.targets, self.ids = [], set()

    def handle_starttag(self, tag, attrs):
        for name, value in attrs:
            if value is None:
                continue
            if name in ("id", "name") and (name == "id" or tag == "a"):
                self.ids.add(value)
            if name in ("href", "src", "poster", "data-voice"):
                self.targets.append(value)


def check() -> int:
    """Every local link, picture, video and anchor of the built site must exist."""
    parsed = {}
    for f in sorted(OUT.rglob("*.html")):
        links = Links()
        links.feed(f.read_text(encoding="utf-8"))
        parsed[f] = links
    problems = []
    for f, links in parsed.items():
        for target in links.targets:
            if re.match(r"^(https?:|mailto:|data:|#$)", target):
                continue
            path, _, anchor = target.partition("#")
            path = path.split("?", 1)[0]
            goal = f if path == "" else (f.parent / path).resolve()
            if not goal.exists():
                problems.append(f"{f.relative_to(OUT)}: {target} does not exist")
            elif anchor and goal.suffix == ".html" and anchor not in parsed.get(goal, Links()).ids:
                problems.append(f"{f.relative_to(OUT)}: {target} has no such anchor")
    for p in problems:
        print("  " + p)
    print(f"{len(parsed)} pages, {len(problems)} problem(s)")
    return len(problems)


def main():
    ctx = Context(version())
    if OUT.exists():
        shutil.rmtree(OUT)
    OUT.mkdir(parents=True)
    copy_assets()
    template = (SITE / "template.html").read_text(encoding="utf-8")
    pages = [read_page(p) for p in sorted((SITE / "pages").rglob("*.html"))] + generated(ctx)
    seen = set()
    for page in pages:
        if page.path in seen:
            sys.exit(f"two pages want the place {page.path}")
        seen.add(page.path)
        target = OUT / page.path
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(render(page, template, ctx), encoding="utf-8")
    size = sum(f.stat().st_size for f in OUT.rglob("*") if f.is_file()) / 1e6
    print(f"wrote {len(pages)} pages to {OUT.relative_to(ROOT)} ({size:.0f} MB with pictures and videos)")
    if "--check" in sys.argv and check():
        sys.exit(1)


if __name__ == "__main__":
    main()
