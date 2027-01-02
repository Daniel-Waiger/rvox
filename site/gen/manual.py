"""The user manual of the website: one page for each chapter of `docs/manual/`.

`pages(ctx)` returns `manual/index.html` and `manual/NN-name.html`, and writes the
search index `manual/search-index.js` into the built site. The index is a script, not
a JSON file, because a page that is opened from the disk cannot fetch a file.

The Markdown is read and converted with the functions of `docs/manual/build_html.py`
(the builder of the one-page manual of the download), so both manuals read it the same
way. That module is only imported, never run.
"""
import html
import importlib.util
import json
import re
import struct
import subprocess
import sys
from html.parser import HTMLParser
from pathlib import Path

MANUAL = Path(__file__).resolve().parents[2] / "docs" / "manual"

# Ids that the frame of the site or this module uses, so no heading may take them.
RESERVED_IDS = {"main", "theme", "m-side", "m-q", "m-status", "m-results"}

# Code spans of the manual that are names of keys (the rules of the manual write keys
# as code): these become <kbd>.
KEY_RE = re.compile(
    r"<code>(Ctrl|Shift|Alt|Enter|Esc|Tab|Space|Backspace|Delete|Home|End|PageUp|PageDown|Up|Down|Left|Right"
    r"|F\d{1,2}|[A-Z0-9/])</code>"
)


def load(path: Path, name: str):
    """Import a Python file by its path, without a `__pycache__` next to it."""
    if name in sys.modules:
        return sys.modules[name]
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    sys.modules[name] = module
    before = sys.dont_write_bytecode
    sys.dont_write_bytecode = True
    try:
        spec.loader.exec_module(module)
    finally:
        sys.dont_write_bytecode = before
    return module


def page_class():
    main = sys.modules.get("__main__")
    if main is not None and hasattr(main, "Page"):
        return main.Page
    return load(Path(__file__).resolve().parents[1] / "build.py", "rvox_site_build").Page


# ---------------------------------------------------------------- pictures and videos


def picture_size(path: Path):
    """Width and height of a PNG or JPEG file, read from its header."""
    data = path.read_bytes()
    if data.startswith(b"\x89PNG\r\n\x1a\n"):
        return struct.unpack(">II", data[16:24])
    if data.startswith(b"\xff\xd8"):
        i = 2
        while i + 9 < len(data):
            if data[i] != 0xFF:
                i += 1
                continue
            marker = data[i + 1]
            if marker == 0xFF:
                i += 1
                continue
            if marker in (0x01,) or 0xD0 <= marker <= 0xD9:
                i += 2
                continue
            if 0xC0 <= marker <= 0xCF and marker not in (0xC4, 0xC8, 0xCC):
                height, width = struct.unpack(">HH", data[i + 5 : i + 9])
                return width, height
            i += 2 + struct.unpack(">H", data[i + 2 : i + 4])[0]
    sys.exit(f"site/gen/manual.py: cannot read the size of {path}")


def video_size(path: Path):
    """Width and height of a video; 1280 x 720 (the size of the manual videos) without ffprobe."""
    try:
        out = subprocess.run(
            ["ffprobe", "-v", "error", "-select_streams", "v:0", "-show_entries", "stream=width,height", "-of", "csv=p=0", str(path)],
            capture_output=True,
            text=True,
            check=True,
        ).stdout.strip()
        width, height = out.split(",")[:2]
        return int(width), int(height)
    except (OSError, ValueError, subprocess.CalledProcessError):
        return 1280, 720


# ---------------------------------------------------------------- Markdown to the site


def plain(fragment: str) -> str:
    """The text of a piece of HTML, on one line."""
    fragment = re.sub(r"</?(p|li|ul|ol|tr|td|th|table|thead|tbody|div|figure|figcaption|h[1-6]|pre|br|hr)\b[^>]*>", " ", fragment)
    return " ".join(html.unescape(re.sub(r"<[^>]+>", "", fragment)).split())


def move_anchors(htm: str) -> str:
    """An anchor on its own line becomes an empty paragraph. Put it into the element that
    follows, so it takes no room and the link lands on the heading or the paragraph."""

    def join(m):
        anchors = "".join(re.findall(r'<a id="[^"]+"></a>', m.group(1)))
        if m.group(2):
            return f"<{m.group(2)}{m.group(3)}>{anchors}"
        return anchors + "\n"

    return re.sub(r'<p>((?:\s*<a id="[^"]+"></a>)+)\s*</p>\s*(?:<(h[1-4]|p)((?:\s[^>]*)?)>)?', join, htm)


def heading_ids(bh, htm: str, authored: set) -> str:
    """The same ids for headings as in the one-page manual, so links like `#orbit` work."""
    used = set(authored) | RESERVED_IDS

    def heading(m):
        level, inner = m.group(1), m.group(3)
        base = bh.slug(inner)
        hid, n = base, 2
        while hid in used:
            hid, n = f"{base}-{n}", n + 1
        used.add(hid)
        return f'<h{level} id="{hid}">{inner}</h{level}>'

    return re.sub(r"<h([1-4])((?:\s[^>]*)?)>(.*?)</h\1>", heading, htm, flags=re.S)


def links(htm: str, source: str, chapter_names: set) -> str:
    """Links to Markdown files become links to pages of the site."""

    def link(m):
        href = m.group(1)
        if re.match(r"^[a-z]+:", href) or href.startswith("#"):
            return m.group(0)
        target, _, frag = href.partition("#")
        if not target.endswith(".md"):
            return m.group(0)
        frag = f"#{frag}" if frag else ""
        if target in chapter_names:
            if target == source and frag:
                return f'href="{frag}"'
            return f'href="{target[:-3]}.html{frag}"'
        if target == "README.md":
            return f'href="index.html{frag}"'
        # A document that is not part of the manual: show it on GitHub.
        path = (MANUAL / target).resolve().relative_to(MANUAL.parents[1]).as_posix()
        return f'href="{{{{repo}}}}/blob/main/{path}{frag}"'

    return re.sub(r'href="([^"]+)"', link, htm)


def media(htm: str) -> str:
    """Videos, pictures with their size, and captions."""

    # A poster picture that links to a video becomes a video player.
    def video(m):
        source, img, caption = m.group(1), m.group(2), m.group(3)
        poster = re.search(r'src="([^"]+)"', img).group(1)
        alt = re.search(r'alt="([^"]*)"', img)
        label = alt.group(1) if alt else "Video"
        width, height = video_size(MANUAL / source)
        audio = "audio/" + Path(source).stem + ".m4a"
        voice = f' data-voice="{audio}"' if (MANUAL / audio).exists() else ""
        out = (
            f'<figure class="mvideo"><video controls preload="none" poster="{poster}" width="{width}" height="{height}" '
            f'aria-label="{label}"{voice}><source src="{source}" type="video/mp4"></video>'
        )
        if caption:
            out += f"<figcaption>{caption}</figcaption>"
        return out + "</figure>"

    htm = re.sub(
        r'<p><a href="(video/[^"]+\.mp4)">\s*(<img[^>]*>)\s*</a></p>(?:\s*<p><em>((?:(?!</p>).)*)</em></p>)?', video, htm, flags=re.S
    )

    # `markdown` reads a bold word inside an italic line as three italic pieces with the
    # bold lost. Put the bold back, so a caption with a name of a control stays whole.
    htm = re.sub(r"</em><em>((?:(?!</?em>).)*)</em><em>", r"<strong>\1</strong>", htm)

    def sized(tag: str) -> str:
        source = re.search(r'src="([^"]+)"', tag).group(1)
        if re.match(r"^[a-z]+:", source):
            return tag
        width, height = picture_size(MANUAL / source)
        # The style keeps a small picture small; the style sheet makes a large one fit.
        return f'<img width="{width}" height="{height}" style="width:{width}px" loading="lazy" decoding="async" {tag[5:]}'

    htm = re.sub(r"<img\s[^>]*>", lambda m: sized(m.group(0)), htm)
    return re.sub(
        r'<p>((?:<a id="[^"]+"></a>\s*)*)(<img\s[^>]*>)</p>(?:\s*<p><em>((?:(?!</p>).)*)</em></p>)?',
        lambda m: f"{m.group(1)}<figure>{m.group(2)}" + (f"<figcaption>{m.group(3)}</figcaption>" if m.group(3) else "") + "</figure>",
        htm,
        flags=re.S,
    )


def marks(htm: str) -> str:
    """Call-outs, the "In short" and "Details" labels, tables and keys."""

    def callout(m):
        kind = "callout" if m.group(2) == "NOTE" else "callout caution"
        return f'<p class="{kind}">{m.group(1)}<b>{m.group(2)}</b> '

    htm = re.sub(r'<p>((?:<a id="[^"]+"></a>)*)(NOTE|CAUTION|WARNING):\s*', callout, htm)
    htm = re.sub(r'<p>((?:<a id="[^"]+"></a>)*)<strong>In short:</strong>', r'<p class="short">\1<strong>In short:</strong>', htm)
    htm = re.sub(r'<p>((?:<a id="[^"]+"></a>)*)<strong>Details</strong></p>', r'<p class="details-label">\1Details</p>', htm)
    htm = htm.replace("<table>", '<div class="scroll"><table>').replace("</table>", "</table></div>")
    return KEY_RE.sub(r"<kbd>\1</kbd>", htm)


def chapter(bh, path: Path, chapter_names: set) -> dict:
    text = bh.read(path)
    authored = re.findall(r'<a id="([^"]+)"', text)
    # A table or a list directly below an anchor line needs a blank line, or `markdown`
    # shows it as plain text.
    source = re.sub(r'^((?:<a id="[^"]+"></a>[ \t]*)+)\n(?=\||- |\d+\. )', r"\1\n\n", text, flags=re.M)
    htm = move_anchors(bh.convert(source))
    htm = heading_ids(bh, htm, set(authored))
    htm = marks(media(links(htm, path.name, chapter_names)))

    # The level-1 heading and the first paragraph go into the head of the page.
    top = re.search(r'<h1 id="[^"]*">(.*?)</h1>\s*', htm, flags=re.S)
    if not top:
        sys.exit(f"site/gen/manual.py: {path.name} has no level-1 heading")
    title_html = top.group(1)
    before, rest = htm[: top.start()], htm[top.end() :]
    lede = ""
    first = re.match(r"<p>((?:(?!</p>).)*)</p>\s*", rest, flags=re.S)
    if first:
        lede, rest = first.group(1), rest[first.end() :]

    return {
        "file": path.name[:-3],
        "number": int(path.name[:2]),
        "anchors": authored,
        "title_anchors": "".join(re.findall(r'<a id="[^"]+"></a>', title_html + before)),
        "title": plain(title_html),
        "title_html": re.sub(r'<a id="[^"]+"></a>', "", title_html),
        "lede": lede,
        "body": rest,
    }


def sections(body: str):
    """(level, anchor, heading text, HTML of the section) for every heading of a chapter."""
    found = list(re.finditer(r'<h([2-4]) id="([^"]+)">(.*?)</h\1>', body, flags=re.S))
    for i, m in enumerate(found):
        end = found[i + 1].start() if i + 1 < len(found) else len(body)
        inner = m.group(3)
        authored = re.search(r'<a id="([^"]+)"></a>', inner)
        yield int(m.group(1)), authored.group(1) if authored else m.group(2), plain(inner), body[m.end() : end]


# ---------------------------------------------------------------- the pages


def search_box() -> str:
    return """<div class="msearch" role="search">
  <label for="m-q">Search the manual</label>
  <input id="m-q" type="search" autocomplete="off" spellcheck="false" aria-controls="m-results">
  <noscript><p class="msearch-status">The search needs JavaScript.</p></noscript>
  <p class="msearch-status" id="m-status" role="status"></p>
  <ol class="msearch-results" id="m-results"></ol>
</div>"""


def side_menu(current: dict, chapters: list) -> str:
    items = []
    for c in chapters:
        here = c is current
        item = f'<li><a href="{c["file"]}.html"{" aria-current=\"page\"" if here else ""}><span>{c["number"]}</span>{html.escape(c["short"])}</a>'
        if here:
            subs = "".join(
                f'<li><a href="#{anchor}">{html.escape(words)}</a></li>' for level, anchor, words, _ in sections(c["body"]) if level == 2
            )
            item += f"<ul>{subs}</ul>"
        items.append(item + "</li>")
    # Closed on a narrow screen. The script opens it where there is room for it at the side.
    return f"""<details class="mside" id="m-side">
<summary>Chapters, sections and search</summary>
<div class="mside-in">
{search_box()}
<nav aria-label="Chapters of the manual">
<ol class="mtoc">
{chr(10).join(items)}
</ol>
<a class="mhome" href="index.html">Start page of the manual</a>
</nav>
</div>
</details>
<script>
(function () {{
  var d = document.getElementById("m-side"), wide = window.matchMedia("(min-width: 901px)");
  d.classList.add("auto");
  function set() {{ d.open = wide.matches; }}
  set();
  if (wide.addEventListener) wide.addEventListener("change", set);
}})();
</script>"""


def pager(current: dict, chapters: list) -> str:
    i = chapters.index(current)

    def link(cls, words, href, title):
        return f'<a class="{cls}" href="{href}"><span>{words}</span>{html.escape(title)}</a>'

    if i > 0:
        back = link("prev", "Previous chapter", chapters[i - 1]["file"] + ".html", chapters[i - 1]["short"])
    else:
        back = link("prev", "Back", "index.html", "Start page of the manual")
    ahead = ""
    if i + 1 < len(chapters):
        ahead = link("next", "Next chapter", chapters[i + 1]["file"] + ".html", chapters[i + 1]["short"])
    return f'<nav class="mpager" aria-label="Previous and next chapter">{back}{ahead}</nav>'


def chapter_body(c: dict, chapters: list) -> str:
    lede = f'<p class="lede">{c["lede"]}</p>' if c["lede"] else ""
    return f"""<div class="wrap page-head mhead">
  <div class="stack">
    <p class="eyebrow"><a href="index.html">Manual</a> / Chapter {c["number"]} of {len(chapters)}</p>
    <h1>{c["title_anchors"]}{c["title_html"]}</h1>
    {lede}
  </div>
</div>
<div class="wrap mlayout">
{side_menu(c, chapters)}
<article class="mtext">
{c["body"]}
{pager(c, chapters)}
</article>
</div>"""


def readme(bh):
    """The entry text, the chapter table and "How to use this manual" of README.md."""
    text = bh.read(MANUAL / "README.md")
    parts = re.split(r"^## +(.+)$", text, flags=re.M)
    intro = parts[0].split("\n", 1)[1].strip()
    named = {parts[i].strip(): parts[i + 1].strip() for i in range(1, len(parts) - 1, 2)}
    rows = re.findall(r"^\| *\d+ *\| *\[([^\]]+)\]\(([^)]+)\.md\) *\| *(.+?) *\|$", named.get("Chapters", ""), flags=re.M)
    how = named.get("How to use this manual", "")
    data = named.get("The example data", "")
    if not (intro and rows and how):
        sys.exit("site/gen/manual.py: README.md of the manual has no entry text, chapter table or 'How to use this manual'")
    return intro, {file: (title, contents) for title, file, contents in rows}, how, data


def index_body(bh, chapters: list, intro: str, how: str, data: str, chapter_names: set) -> str:
    items = "\n".join(
        f'<li><a href="{c["file"]}.html"><span class="n">{c["number"]:02d}</span><b>{html.escape(c["short"])}</b>'
        f'<span class="c">{html.escape(c["contents"])}</span></a></li>'
        for c in chapters
    )
    # The bullet about the search of the one-page manual does not apply to this site.
    bullets = "\n".join(line for line in how.splitlines() if "index.html" not in line)
    bullets += "\n- To find a topic, type one or more words in the **Search the manual** field above."
    intro_html = marks(links(bh.convert(intro), "README.md", chapter_names))
    intro_html = intro_html.replace("<p>", '<p class="lede">', 1)
    how_html = marks(links(bh.convert(bullets), "README.md", chapter_names))
    data_html = marks(links(bh.convert(data), "README.md", chapter_names)) if data else ""
    return f"""<div class="wrap page-head mhead">
  <div class="stack">
    <p class="eyebrow">Manual</p>
    <h1>User manual</h1>
    {intro_html}
  </div>
</div>
<div class="wrap mindex">
{search_box()}
<section class="mtext" aria-labelledby="chapters">
<h2 id="chapters">Chapters</h2>
<ol class="mchapters">
{items}
</ol>
</section>
<section class="mtext" aria-labelledby="how-to-use">
<h2 id="how-to-use">How to use this manual</h2>
{how_html}
{data_html}
</section>
</div>"""


class Ids(HTMLParser):
    def __init__(self):
        super().__init__()
        self.ids = []

    def handle_starttag(self, tag, attrs):
        self.ids.extend(value for name, value in attrs if name == "id" and value)


def self_check(bh, chapters: list, bodies: dict):
    """Every anchor of the Markdown and every help topic must be in the pages, once."""
    problems = []
    everywhere = set()
    for c in chapters:
        parser = Ids()
        parser.feed(bodies[c["file"]])
        have = set(parser.ids)
        everywhere |= have
        problems += [f"{c['file']}.md: the anchor '{a}' is not in {c['file']}.html" for a in c["anchors"] if a not in have]
        problems += [f"{c['file']}.html: the id '{a}' is there more than once" for a in sorted(have) if parser.ids.count(a) > 1]
    problems += [f"help topic '{t}' (docs/dev/help-topics.md) has no anchor in any chapter page" for t in bh.topic_ids() if t not in everywhere]
    if problems:
        sys.exit("site/gen/manual.py: the manual pages are not complete\n  " + "\n  ".join(problems))


def search_index(chapters: list) -> str:
    """For each section: chapter, anchor, heading and plain text."""
    rows = []
    for i, c in enumerate(chapters):
        first = re.search(r"<h[2-4] ", c["body"])
        head = c["lede"] + " " + c["body"][: first.start() if first else len(c["body"])]
        rows.append([i, "", c["title"], plain(head)])
        rows += [[i, anchor, words, plain(part)] for _, anchor, words, part in sections(c["body"])]
    data = {"chapters": [[c["file"] + ".html", c["short"]] for c in chapters], "sections": rows}
    return "window.RVOX_SEARCH=" + json.dumps(data, ensure_ascii=False, separators=(",", ":")) + ";\n"


def pages(ctx) -> list:
    Page = page_class()
    bh = load(MANUAL / "build_html.py", "rvox_manual_build_html")
    paths = bh.chapters()
    chapter_names = {p.name for p in paths}
    intro, table, how, data = readme(bh)

    chapters = []
    for path in paths:
        c = chapter(bh, path, chapter_names)
        short, contents = table.get(c["file"], (c["title"], ""))
        c["short"], c["contents"] = short, contents
        chapters.append(c)

    bodies = {c["file"]: chapter_body(c, chapters) for c in chapters}
    self_check(bh, chapters, bodies)

    out = ctx.site / "_out" / "manual"
    out.mkdir(parents=True, exist_ok=True)
    (out / "search-index.js").write_text(search_index(chapters), encoding="utf-8")

    head = '<link rel="stylesheet" href="{{root}}assets/manual.css">\n<script src="{{root}}assets/manual.js" defer></script>'
    made = [
        Page(
            "manual/index.html",
            "User manual",
            index_body(bh, chapters, intro, how, data, chapter_names),
            description=intro.splitlines()[0],
            area="manual",
            nav="manual",
            head=head,
        )
    ]
    made += [
        Page(
            f"manual/{c['file']}.html",
            f"{c['short']} · Manual",
            bodies[c["file"]],
            description=f"RVox user manual, chapter {c['number']}: {c['contents']}",
            area="manual",
            nav="manual",
            head=head,
        )
        for c in chapters
    ]
    return made
