# The RVox website

This folder is the source of <https://daniel-waiger.github.io/rvox/>. It is a set of static
files without a framework. Pictures, videos and audio are not copied here: the build takes them from
`docs/`.

| Path | What it is |
|---|---|
| `build.py` | Makes the site in `_out` (not committed) |
| `template.html` | The frame of every page: header and footer |
| `pages/` | Hand-written pages |
| `gen/` | Pages that are made from the repository (the manual, the changes) |
| `assets/` | Stylesheets, script, fonts |

## Build and check

You need Python 3 and the module `markdown` (for the manual).

```
pip install markdown
python site/build.py --check
```

`--check` reports every broken local link, picture, video and anchor, and ends with an error
when there is one.

## Look at the result

```
cd site/_out
python -m http.server
```

Then open <http://localhost:8000/>. The page `404.html` takes its styles and links from the
public address (see the comment in the page), so it looks right only when the site is
published.

## Add a page

**Written by hand:** add `pages/name.html`. It starts with a head between `---` lines, then
the HTML of the page body.

```
---
title: The title
description: One or two sentences.
area: 3d
nav: 3d
---
<div class="wrap page-head">
  <div class="stack">
    <p class="eyebrow">Area</p>
    <h1>Headline</h1>
    <p class="lede">What the page holds.</p>
  </div>
</div>
```

In the page you can write `{{root}}`, `{{version}}`, `{{download}}`, `{{repo}}` and
`{{site_url}}`. Never write the current version number or a download address by hand. To put
the page in the header menu, add it to `NAV` in `build.py`.

**Made from the repository:** add `gen/name.py` with a function `pages(ctx)` that returns a
list of `Page` objects. `gen/changes.py` is a small example.

An optional head line `head:` adds lines to `<head>`, for example a stylesheet of the page.
The build does not fill in `{{...}}` marks in that line: write the plain path.

## Design rules, in short

- One layout, two looks: concrete grey (light) and slate grey (dark).
- All colours come from the variables of `assets/site.css`. No colour values in a page.
- Each area has the colour of its section in the program: set `area:` in the page head.
- Thin condensed headlines, monospaced labels, hairlines. No cards, shadows, gradients or
  icon fonts. Text is left-aligned.
- Use the real pictures of the repository, with `width`, `height`, `alt` and a caption that
  says what data they show. Videos on the inner pages do not start by themselves.
- Simple English. Only facts from the documents of the repository, with their limits.
- No name of a scanner maker or product. The one exception is in the limits on
  `developers.html`.

## Publishing

The workflow `.github/workflows/pages.yml` builds and publishes the site when `site/`,
`docs/`, `Cargo.toml` or the workflow change on `main`. You can also start it by hand.

**One step by hand, once, by the owner of the repository:** on GitHub, open
**Settings**, **Pages**, and set **Source** to **GitHub Actions**.
