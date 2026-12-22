#!/usr/bin/env python3
"""Build the single-page HTML user manual from the Markdown chapters.

    python docs/manual/build_html.py            # writes docs/manual/index.html
    python docs/manual/build_html.py --check    # also verifies anchors and links, exit 1 on problems

The program's "i" buttons open `index.html#<help topic id>`, so the page keeps
every `<a id="...">` anchor of the chapters. Pictures and videos stay where
they are (`img/`, `video/`), next to `index.html`.

Needs the `markdown` package (python -m pip install markdown).
"""

import html
import io
import re
import sys
from pathlib import Path

import markdown

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
TOPICS_FILE = ROOT / "docs" / "dev" / "help-topics.md"
CHAPTER_RE = re.compile(r"^(\d\d)-[a-z0-9-]+\.md$")

CSS = """
:root { --bg:#fbfaf8; --fg:#22252b; --muted:#666c78; --line:#dcd9d2; --card:#f1efea; --accent:#2f5d9e;
        --note:#e8f0fb; --caution:#fdf0d8; --short:#eaf4ea; --code:#efece6; }
@media (prefers-color-scheme: dark) {
  :root { --bg:#17191d; --fg:#e3e1dc; --muted:#9aa0ab; --line:#32363e; --card:#1f2228; --accent:#8fb4ee;
          --note:#1c2a40; --caution:#3d2f14; --short:#1c2f22; --code:#22262d; }
}
* { box-sizing: border-box; }
html { scroll-behavior: smooth; scroll-padding-top: 16px; }
body { margin:0; background:var(--bg); color:var(--fg); font:16px/1.6 "Segoe UI", system-ui, sans-serif; }
.layout { display:grid; grid-template-columns: 290px minmax(0, 1fr); min-height:100vh; }
nav { position:sticky; top:0; align-self:start; height:100vh; overflow-y:auto; padding:22px 16px 40px;
      border-right:1px solid var(--line); background:var(--card); font-size:14px; }
nav .brand { font-size:19px; font-weight:650; margin:0 0 2px; }
nav .sub { color:var(--muted); margin:0 0 16px; }
nav a { display:block; color:var(--fg); text-decoration:none; padding:3px 8px; border-radius:5px; }
nav a:hover { background:var(--line); }
nav a.ch { font-weight:600; margin-top:10px; }
nav a.sec { color:var(--muted); padding-left:20px; }
main { padding:34px 48px 120px; max-width:1020px; }
h1 { font-size:30px; line-height:1.25; margin:64px 0 12px; padding-top:18px; border-top:2px solid var(--line); }
main > h1:first-child, main > section:first-child h1 { border-top:0; margin-top:0; padding-top:0; }
h2 { font-size:23px; margin:44px 0 10px; }
h3 { font-size:18.5px; margin:32px 0 8px; }
h4 { font-size:16px; margin:22px 0 6px; }
a { color:var(--accent); }
p, li { max-width:78ch; }
img { max-width:100%; height:auto; border:1px solid var(--line); border-radius:6px; display:block; margin:14px 0 4px; }
video { max-width:100%; border:1px solid var(--line); border-radius:6px; display:block; margin:14px 0 6px; background:#000; }
p > em:only-child { color:var(--muted); font-size:14.5px; }
table { border-collapse:collapse; margin:14px 0 18px; font-size:15px; display:block; overflow-x:auto; max-width:100%; }
th, td { border:1px solid var(--line); padding:7px 11px; text-align:left; vertical-align:top; }
th { background:var(--card); }
code { background:var(--code); padding:1px 5px; border-radius:4px; font:14px Consolas, "Cascadia Mono", monospace; }
pre { background:var(--code); padding:13px 16px; border-radius:6px; overflow-x:auto; }
pre code { background:none; padding:0; }
p.short { background:var(--short); border-left:4px solid #5aa469; padding:10px 14px; border-radius:0 6px 6px 0; }
p.note { background:var(--note); border-left:4px solid var(--accent); padding:10px 14px; border-radius:0 6px 6px 0; }
p.caution { background:var(--caution); border-left:4px solid #d39a2c; padding:10px 14px; border-radius:0 6px 6px 0; }
a[id] { scroll-margin-top:16px; }
:target, a:target + h2, a:target + h3, a:target + h4 { animation: flash 2.2s ease-out; }
@keyframes flash { from { background: rgba(255, 196, 0, .38); } to { background: transparent; } }
footer { margin-top:70px; color:var(--muted); font-size:14px; border-top:1px solid var(--line); padding-top:14px; }
@media (max-width: 900px) { .layout { grid-template-columns: 1fr; } nav { position:static; height:auto; border-right:0;
  border-bottom:1px solid var(--line); } main { padding:24px 18px 80px; } }
@media print { nav { display:none; } .layout { display:block; } main { max-width:none; padding:0; } }
"""


def read(path: Path) -> str:
    return io.open(path, encoding="utf-8").read()


def chapters():
    return sorted(p for p in HERE.iterdir() if CHAPTER_RE.match(p.name))


def topic_ids():
    if not TOPICS_FILE.exists():
        return []
    return re.findall(r"^\| `([a-z0-9.-]+)` \|", read(TOPICS_FILE), flags=re.M)


def slug(text: str) -> str:
    s = re.sub(r"<[^>]+>", "", text).strip().lower()
    s = re.sub(r"[^a-z0-9]+", "-", s).strip("-")
    return s or "section"


def convert(md_text: str) -> str:
    return markdown.markdown(md_text, extensions=["tables", "fenced_code", "sane_lists", "md_in_html"], output_format="html5")


def build():
    problems = []
    nav = []
    body = []
    chapter_names = {p.name for p in chapters()}
    # Anchors written in the chapters win; generated heading ids avoid them.
    used_heading_ids = set()
    for path in [HERE / "README.md", *chapters()]:
        if path.exists():
            used_heading_ids.update(re.findall(r'<a id="([^"]+)"', read(path)))

    intro = HERE / "README.md"
    if intro.exists():
        text = read(intro)
        body.append(f'<section id="start">{rewrite(convert(text), "README.md", chapter_names, problems, used_heading_ids, nav, top=True)}</section>')

    for path in chapters():
        num = CHAPTER_RE.match(path.name).group(1)
        htm = convert(read(path))
        htm = rewrite(htm, path.name, chapter_names, problems, used_heading_ids, nav, chapter_id=f"chapter-{num}")
        body.append(f'<section id="chapter-{num}">{htm}</section>')

    nav_html = "\n".join(nav)
    page = f"""<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>RVox user manual</title><style>{CSS}</style></head>
<body><div class="layout">
<nav><p class="brand">RVox</p><p class="sub">User manual</p>
{nav_html}
</nav>
<main>
{chr(10).join(body)}
<footer>RVox user manual. Made from the Markdown chapters in <code>docs/manual</code> by <code>build_html.py</code>.</footer>
</main></div></body></html>
"""
    return page, problems


def rewrite(htm, source_name, chapter_names, problems, used_ids, nav, chapter_id=None, top=False):
    # Headings: give ids, collect the navigation.
    first_h1 = [True]

    def heading(m):
        level, attrs, inner = int(m.group(1)), m.group(2) or "", m.group(3)
        if "id=" in attrs:
            return m.group(0)
        hid = slug(inner)
        if level == 1 and chapter_id and first_h1[0]:
            first_h1[0] = False
            nav.append(f'<a class="ch" href="#{chapter_id}">{re.sub("<[^>]+>", "", inner)}</a>')
            return f"<h1>{inner}</h1>"
        base, n = hid, 2
        while hid in used_ids:
            hid = f"{base}-{n}"
            n += 1
        used_ids.add(hid)
        if level == 2 and not top:
            nav.append(f'<a class="sec" href="#{hid}">{re.sub("<[^>]+>", "", inner)}</a>')
        if level == 1 and top:
            nav.append(f'<a class="ch" href="#start">{re.sub("<[^>]+>", "", inner)}</a>')
        return f'<h{level} id="{hid}">{inner}</h{level}>'

    htm = re.sub(r"<h([1-4])((?:\s[^>]*)?)>(.*?)</h\1>", heading, htm, flags=re.S)

    # Links between chapters become links inside the page.
    def link(m):
        href = m.group(1)
        if re.match(r"^[a-z]+:", href) or href.startswith("#"):
            return m.group(0)
        target, _, frag = href.partition("#")
        name = target.split("/")[-1]
        if name in chapter_names or name == "README.md":
            num = CHAPTER_RE.match(name).group(1) if name in chapter_names else None
            new = f"#{frag}" if frag else (f"#chapter-{num}" if num else "#start")
            return f'href="{new}"'
        if target.endswith(".md"):
            # A document outside the manual (for example the developer notes): link to the file.
            return m.group(0)
        if not (HERE / target).exists():
            problems.append(f"{source_name}: link target not found: {href}")
        return m.group(0)

    htm = re.sub(r'href="([^"]+)"', link, htm)

    # Pictures must exist.
    for src in re.findall(r'<img[^>]*\ssrc="([^"]+)"', htm):
        if not re.match(r"^[a-z]+:", src) and not (HERE / src).exists():
            problems.append(f"{source_name}: picture not found: {src}")

    # A poster picture that links to a video becomes a video player.
    def video(m):
        href, img = m.group(1), m.group(2)
        poster = re.search(r'src="([^"]+)"', img)
        alt = re.search(r'alt="([^"]*)"', img)
        p = f' poster="{poster.group(1)}"' if poster else ""
        label = html.escape(alt.group(1)) if alt else "Video"
        return f'<video controls preload="none"{p} aria-label="{label}"><source src="{href}" type="video/mp4"></video>'

    htm = re.sub(r'<a href="([^"]+\.mp4)">\s*(<img[^>]*>)\s*</a>', video, htm)

    # Call-outs.
    htm = re.sub(r"<p><strong>In short:</strong>", '<p class="short"><strong>In short:</strong>', htm)
    htm = re.sub(r"<p>NOTE:", '<p class="note"><strong>NOTE:</strong>', htm)
    htm = re.sub(r"<p>CAUTION:", '<p class="caution"><strong>CAUTION:</strong>', htm)
    return htm


def check(page, problems):
    ids = re.findall(r'\sid="([^"]+)"', page)
    dup = sorted({i for i in ids if ids.count(i) > 1})
    for d in dup:
        problems.append(f"anchor defined more than once: {d}")
    have = set(ids)
    missing = [t for t in topic_ids() if t not in have]
    for t in missing:
        problems.append(f"help topic without an anchor in the manual: {t}")
    for frag in set(re.findall(r'href="#([^"]+)"', page)):
        if frag not in have:
            problems.append(f"link to a missing anchor: #{frag}")
    return problems


def main():
    page, problems = build()
    out = HERE / "index.html"
    io.open(out, "w", encoding="utf-8", newline="\n").write(page)
    n_topics = len(topic_ids())
    print(f"wrote {out.relative_to(ROOT)} ({len(page) // 1024} KB, {len(chapters())} chapters, {n_topics} help topics)")
    if "--check" in sys.argv:
        problems = check(page, problems)
        for p in problems:
            print("PROBLEM:", p)
        print(f"{len(problems)} problem(s)")
        sys.exit(1 if problems else 0)
    for p in problems:
        print("warning:", p)


if __name__ == "__main__":
    main()
