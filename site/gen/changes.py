"""The page `changes.html`, made from `docs/changes.json`.

`docs/changes.json` is the single source of what changed in each version: the program shows
the same texts before an update. Edit that file, not this page.
"""
import datetime
import json
import sys
from html import escape

# The loaded build module: `python site/build.py` runs it as `__main__`.
build = next(m for m in (sys.modules.get("__main__"), sys.modules.get("build")) if hasattr(m, "Page"))

# Limits that belong to a version. They are not changes, so they are not in the JSON file.
NOTES = {
    "0.2.0": (
        "The analysis tools, the light controls and the software updates are new in this version. "
        "They were tested with synthetic scans and a software graphics driver only, not yet on a "
        "real graphics card or on real scans. Check some counts by hand before you use the numbers."
    ),
}


def text(value: str) -> str:
    """A text of the JSON file, safe in HTML and never read as a `{{mark}}` of the build."""
    return escape(value).replace("{", "&#123;")


def order(entry: dict) -> tuple:
    return tuple(int(part) for part in entry["version"].split("."))


def date_words(date: str) -> str:
    if not date:
        return "not released yet"
    day = datetime.date.fromisoformat(date)
    words = f"{day.day} {day.strftime('%B')} {day.year}"
    return f'<time datetime="{day.isoformat()}">{words}</time>'


def release(entry: dict, current: str) -> str:
    number = entry["version"]
    anchor = "v" + number.replace(".", "-")
    badge = '\n      <span class="badge">current</span>' if number == current else ""
    items = "\n".join(
        f"      <li>\n        <h3>{text(item['title'])}</h3>\n"
        f"        <p>{text(' '.join(item['text']))}</p>\n      </li>"
        for item in entry["items"]
    )
    note = ""
    if number in NOTES:
        note = (
            f'\n    <p class="callout caution"><b>LIMIT</b>{escape(NOTES[number])} '
            '<a href="{{root}}developers.html#limits">All limits</a>.</p>'
        )
    return f"""<section class="wrap release" id="{anchor}" aria-labelledby="{anchor}-h">
  <div class="release-id">
    <h2 id="{anchor}-h">{text(number)}</h2>
    <p class="mono muted">{date_words(entry.get('date', ''))}</p>{badge}
  </div>
  <div class="release-body">{note}
    <ul class="items">
{items}
    </ul>
  </div>
</section>"""


def pages(ctx) -> list:
    data = json.loads((ctx.root / "docs" / "changes.json").read_text(encoding="utf-8"))
    versions = sorted(data["versions"], key=order, reverse=True)
    jumps = "\n".join(
        f'      <a href="#v{entry["version"].replace(".", "-")}">{text(entry["version"])}</a>' for entry in versions
    )
    releases = "\n\n".join(release(entry, ctx.version) for entry in versions)
    body = f"""<div class="wrap page-head">
  <div class="stack">
    <p class="eyebrow">Changes</p>
    <h1>What changed</h1>
    <p class="lede">Every version, newest first. The program shows the same texts before an update.</p>
    <nav class="jump" aria-label="Versions">
{jumps}
      <a href="#updates">How updates work</a>
    </nav>
  </div>
</div>

{releases}

<section class="wrap band" id="updates">
  <div class="box">
    <h2>How updates work</h2>
    <ul class="ticks">
      <li>RVox looks for a new version once a day.</li>
      <li>When there is one, it shows these notes. You decide if it installs.</li>
      <li>You can skip a version.</li>
      <li>RVox keeps the version that you had. You can go back to it from the <b>Help</b> menu.</li>
      <li>Versions before 0.2.0 cannot update themselves. Download a newer version by hand one time.</li>
      <li>Updates from inside the program are for the Windows download, in a folder where you can write.</li>
    </ul>
    <a class="more" href="{{{{root}}}}manual/07-menus-and-tools.html#update">Updates in the manual</a>
  </div>
</section>
"""
    return [
        build.Page(
            "changes.html",
            "What changed",
            body,
            description="What changed in each version of RVox, newest first, and how the software updates work.",
            area="changes",
            nav="changes",
            head='<link rel="stylesheet" href="assets/pages.css">',
        )
    ]
