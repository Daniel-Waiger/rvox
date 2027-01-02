#!/usr/bin/env python3
"""Build the single-page HTML user manual from the Markdown chapters.

    python docs/manual/build_html.py            # writes docs/manual/index.html
    python docs/manual/build_html.py --check    # also verifies anchors and links, exit 1 on problems

The program's "i" buttons open `index.html#<help topic id>`, so the page keeps
every `<a id="...">` anchor of the chapters. Pictures and videos stay where
they are (`img/`, `video/`, `audio/`), next to `index.html`.

The page has a search bar (the `JS` text below). It searches the text of the
page in the browser: each heading with the text below it is one result.
`index.html?q=tolerance` opens the page with a search.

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
VOICE_JS = ROOT / "site" / "assets" / "voice.js"  # the "Voice on" button, shared with the website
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
nav { position:sticky; top:0; align-self:start; height:100vh; display:flex; flex-direction:column;
      border-right:1px solid var(--line); background:var(--card); font-size:14px; }
nav .navhead { padding:22px 16px 10px; border-bottom:1px solid var(--line); }
nav .navbody { flex:1; overflow-y:auto; padding:6px 16px 40px; }
nav .brand { font-size:19px; font-weight:650; margin:0 0 2px; }
nav .sub { color:var(--muted); margin:0 0 12px; }
.search { position:relative; }
.search input { width:100%; font:inherit; color:var(--fg); background:var(--bg); border:1px solid var(--line);
      border-radius:6px; padding:7px 30px 7px 10px; outline:none; }
.search input:focus { border-color:var(--accent); box-shadow:0 0 0 2px color-mix(in srgb, var(--accent) 30%, transparent); }
.search input::-webkit-search-cancel-button { display:none; }
.search button { position:absolute; right:4px; top:4px; width:24px; height:24px; border:0; border-radius:4px; background:none;
      color:var(--muted); font-size:16px; line-height:1; cursor:pointer; display:none; }
.search button:hover { background:var(--line); color:var(--fg); }
.search.has-text button { display:block; }
.searchinfo { color:var(--muted); font-size:12.5px; margin:7px 2px 0; min-height:17px; }
kbd { font:12px Consolas, "Cascadia Mono", monospace; background:var(--bg); border:1px solid var(--line); border-bottom-width:2px;
      border-radius:4px; padding:0 4px; }
#hits { display:none; }
nav.searching #toc { display:none; }
nav.searching #hits { display:block; }
nav a.hit { padding:7px 8px; margin:2px 0; border:1px solid transparent; }
nav a.hit.sel { background:var(--bg); border-color:var(--line); }
.hit .t { display:block; font-weight:600; }
.hit .c { display:block; color:var(--muted); font-size:12px; }
.hit .s { display:block; color:var(--muted); font-size:12.5px; line-height:1.4; margin-top:2px; }
mark { background:rgba(255, 196, 0, .45); color:inherit; border-radius:2px; padding:0 1px; }
.found { animation: flash 2.2s ease-out; }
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
  border-bottom:1px solid var(--line); } nav .navbody { max-height:42vh; } main { padding:24px 18px 80px; } }
@media print { nav { display:none; } .layout { display:block; } main { max-width:none; padding:0; } }
"""

# Search of the page, in the page: no server and no other file is necessary, so it also
# works when the "i" buttons of the program open the manual from the disk.
JS = r"""
(function () {
  var nav = document.querySelector('nav'), box = document.getElementById('q'), wrap = box.parentNode;
  var hits = document.getElementById('hits'), info = document.getElementById('searchinfo');
  var IDLE = info.innerHTML, MAX = 40, units = [], shown = [], sel = -1;

  // One unit = one heading and the text below it, up to the next heading.
  var chapter = '', cur = null;
  document.querySelectorAll('main h1, main h2, main h3, main h4, main p, main li, main tr, main pre').forEach(function (el) {
    if (el.closest('footer')) return;
    if (/^H[1-4]$/.test(el.tagName)) {
      var title = el.textContent.trim();
      if (el.tagName === 'H1') chapter = title;
      cur = { el: el, title: title, chapter: chapter === title ? '' : chapter, low: title.toLowerCase(), blocks: [], all: '' };
      units.push(cur);
    } else if (cur && !el.parentElement.closest('li, tr')) {
      var text = el.textContent.replace(/\s+/g, ' ').trim();
      if (text) cur.blocks.push({ el: el, text: text, low: text.toLowerCase() });
    }
  });
  units.forEach(function (u) { u.all = u.low + ' ' + u.blocks.map(function (b) { return b.low; }).join(' '); });

  function words(text) { return text.toLowerCase().split(/\s+/).filter(Boolean); }
  function count(hay, w) { var n = 0, i = -1; while ((i = hay.indexOf(w, i + 1)) >= 0 && n < 6) n++; return n; }
  function esc(t) { return t.replace(/[&<>"]/g, function (c) { return { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]; }); }
  function rx(ws) {
    var sorted = ws.slice().sort(function (a, b) { return b.length - a.length; });
    return new RegExp('(' + sorted.map(function (w) { return w.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'); }).join('|') + ')', 'gi');
  }
  function marked(text, ws) {
    var re = rx(ws), out = '', last = 0, m;
    while ((m = re.exec(text))) {
      out += esc(text.slice(last, m.index)) + '<mark>' + esc(m[0]) + '</mark>';
      last = m.index + m[0].length;
    }
    return out + esc(text.slice(last));
  }

  // Every word of the question must be in the unit. Words in the heading count most.
  function find(ws) {
    var out = [];
    units.forEach(function (u, order) {
      for (var i = 0; i < ws.length; i++) if (u.all.indexOf(ws[i]) < 0) return;
      var score = 0, best = null, bestN = 0;
      ws.forEach(function (w) { if (u.low.indexOf(w) >= 0) score += 20; score += count(u.all, w); });
      if (u.low === ws.join(' ')) score += 30;
      u.blocks.forEach(function (b) {
        var n = ws.filter(function (w) { return b.low.indexOf(w) >= 0; }).length;
        if (n > bestN) { best = b; bestN = n; }
      });
      out.push({ u: u, best: best, score: score, order: order });
    });
    out.sort(function (a, b) { return b.score - a.score || a.order - b.order; });
    return out;
  }

  function snippet(b, ws) {
    var at = -1;
    ws.forEach(function (w) { var i = b.low.indexOf(w); if (i >= 0 && (at < 0 || i < at)) at = i; });
    var from = Math.max(0, at - 50), to = Math.min(b.text.length, from + 150);
    if (from > 0) from = b.text.indexOf(' ', from) + 1 || from;
    return (from > 0 ? '… ' : '') + marked(b.text.slice(from, to), ws) + (to < b.text.length ? ' …' : '');
  }

  function clearMarks() {
    document.querySelectorAll('main mark.sr').forEach(function (m) {
      var parent = m.parentNode;
      parent.replaceChild(document.createTextNode(m.textContent), m);
      parent.normalize();
    });
  }
  function markIn(el, ws) {
    var re = rx(ws), nodes = [], walker = document.createTreeWalker(el, NodeFilter.SHOW_TEXT), n;
    while ((n = walker.nextNode())) nodes.push(n);
    nodes.forEach(function (node) {
      var text = node.nodeValue, last = 0, m, frag = null;
      re.lastIndex = 0;
      while ((m = re.exec(text))) {
        frag = frag || document.createDocumentFragment();
        frag.appendChild(document.createTextNode(text.slice(last, m.index)));
        var mark = document.createElement('mark');
        mark.className = 'sr';
        mark.textContent = m[0];
        frag.appendChild(mark);
        last = m.index + m[0].length;
      }
      if (frag) { frag.appendChild(document.createTextNode(text.slice(last))); node.parentNode.replaceChild(frag, node); }
    });
  }

  function select(i, scroll) {
    sel = i;
    hits.querySelectorAll('a.hit').forEach(function (a, k) {
      a.classList.toggle('sel', k === i);
      if (k === i && scroll) a.scrollIntoView({ block: 'nearest' });
    });
  }

  // Go to a result: show the place in the text and mark the words there.
  function open(i) {
    var h = shown[i];
    if (!h) return;
    select(i, true);
    var ws = words(box.value);
    clearMarks();
    markIn(h.u.el, ws);
    h.u.blocks.forEach(function (b) { markIn(b.el, ws); });
    var target = h.best && h.u.low.indexOf(ws[0]) < 0 ? h.best.el : h.u.el;
    var id = h.u.el.id || (h.u.el.closest('section') || {}).id;
    if (id) history.replaceState(null, '', '#' + id);
    target.scrollIntoView({ block: target === h.u.el ? 'start' : 'center' });
    target.classList.remove('found');
    void target.offsetWidth;
    target.classList.add('found');
  }

  function run() {
    var ws = words(box.value);
    wrap.classList.toggle('has-text', box.value.length > 0);
    if (!ws.length) {
      nav.classList.remove('searching');
      hits.innerHTML = '';
      info.innerHTML = IDLE;
      shown = [];
      sel = -1;
      clearMarks();
      return;
    }
    var all = find(ws);
    shown = all.slice(0, MAX);
    nav.classList.add('searching');
    info.textContent = all.length === 0 ? 'No section has all these words.'
      : all.length === 1 ? '1 section.'
      : all.length > MAX ? all.length + ' sections. The first ' + MAX + ' are shown.'
      : all.length + ' sections.';
    hits.innerHTML = shown.map(function (h, i) {
      var id = h.u.el.id || (h.u.el.closest('section') || {}).id || '';
      return '<a class="hit" data-i="' + i + '" href="' + '#' + esc(id) + '"><span class="t">' + marked(h.u.title, ws) + '</span>'
        + (h.u.chapter ? '<span class="c">' + esc(h.u.chapter) + '</span>' : '')
        + (h.best ? '<span class="s">' + snippet(h.best, ws) + '</span>'
          : h.u.blocks.length ? '<span class="s">' + esc(h.u.blocks[0].text.slice(0, 120)) + (h.u.blocks[0].text.length > 120 ? ' …' : '') + '</span>' : '')
        + '</a>';
    }).join('');
    hits.parentNode.scrollTop = 0;
    select(shown.length ? 0 : -1, false);
  }

  box.addEventListener('input', run);
  hits.addEventListener('click', function (e) {
    var a = e.target.closest('a.hit');
    if (a) { e.preventDefault(); open(+a.getAttribute('data-i')); }
  });
  wrap.querySelector('button').addEventListener('click', function () { box.value = ''; run(); box.focus(); });
  box.addEventListener('keydown', function (e) {
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      if (shown.length) select((sel + (e.key === 'ArrowDown' ? 1 : shown.length - 1)) % shown.length, true);
    } else if (e.key === 'Enter') {
      e.preventDefault();
      open(Math.max(sel, 0));
    } else if (e.key === 'Escape') {
      if (box.value) { box.value = ''; run(); } else box.blur();
    }
  });
  document.addEventListener('keydown', function (e) {
    var typing = /^(INPUT|TEXTAREA|SELECT)$/.test((e.target.tagName || ''));
    if ((e.key === '/' && !typing && !e.ctrlKey && !e.metaKey && !e.altKey) || ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k')) {
      e.preventDefault();
      box.focus();
      box.select();
    }
  });

  // index.html?q=words starts with a search (the fragment still selects the place).
  var q = new URLSearchParams(location.search).get('q');
  if (q) { box.value = q; run(); if (!location.hash) open(0); }
})();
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
<nav><div class="navhead"><p class="brand">RVox</p><p class="sub">User manual</p>
<div class="search" role="search"><input id="q" type="search" placeholder="Search the manual" aria-label="Search the manual" autocomplete="off" spellcheck="false">
<button type="button" title="Clear the search" aria-label="Clear the search">&times;</button></div>
<p class="searchinfo" id="searchinfo" aria-live="polite">Press <kbd>/</kbd> to search.</p></div>
<div class="navbody"><div id="toc">
{nav_html}
</div><div id="hits"></div></div>
</nav>
<main>
{chr(10).join(body)}
<footer>RVox user manual. Made from the Markdown chapters in <code>docs/manual</code> by <code>build_html.py</code>.</footer>
</main></div>
<script>{JS}</script>
<script>{read(VOICE_JS)}</script>
</body></html>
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
        audio = f"audio/{Path(href).stem}.m4a"
        voice = f' data-voice="{audio}"' if (HERE / audio).exists() else ""
        return f'<video controls preload="none"{p} aria-label="{label}"{voice}><source src="{href}" type="video/mp4"></video>'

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
    for audio in re.findall(r'<video[^>]*\sdata-voice="([^"]+)"', page):
        if not (HERE / audio).exists():
            problems.append(f"audio file not found: {audio}")
    have = set(ids)
    missing = [t for t in topic_ids() if t not in have]
    for t in missing:
        problems.append(f"help topic without an anchor in the manual: {t}")
    for needed in ('id="q"', 'id="hits"', 'id="toc"', 'id="searchinfo"'):
        if needed not in page:
            problems.append(f"search bar: {needed} is not in the page")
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
