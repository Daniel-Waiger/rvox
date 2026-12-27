"""Write the README's "downloads" and "stars" badges as SVG files.

    python tools/make_badges.py OUTPUT_FOLDER

Run twice a day by .github/workflows/badges.yml. It needs the GitHub CLI (`gh`)
with a token, and reads the repository name from GITHUB_REPOSITORY.
"""

import json
import os
import subprocess
import sys
from pathlib import Path


def ask_github(path):
    """Return GitHub's answer to one API request."""
    out = subprocess.run(["gh", "api", path], check=True, capture_output=True, text=True).stdout
    return json.loads(out)


def count_downloads(repo):
    """Add up the downloads of every .zip file of every published release."""
    total = 0
    page = 1
    while True:
        releases = ask_github(f"repos/{repo}/releases?per_page=100&page={page}")
        if not releases:
            return total
        for release in releases:
            if release["draft"]:
                continue
            for asset in release["assets"]:
                if asset["name"].endswith(".zip"):
                    total += asset["download_count"]
        page += 1


def box_width(text):
    """Width in pixels of one half of a badge: 7 per character, plus 10 of margin."""
    return 7 * len(text) + 10


def badge(label, value):
    """A two-part badge: grey label on the left, blue value on the right."""
    left = box_width(label)
    right = box_width(value)
    width = left + right
    return f"""<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="20" role="img" aria-label="{label}: {value}">
  <title>{label}: {value}</title>
  <clipPath id="round"><rect width="{width}" height="20" rx="3"/></clipPath>
  <g clip-path="url(#round)">
    <rect width="{left}" height="20" fill="#555"/>
    <rect x="{left}" width="{right}" height="20" fill="#007ec6"/>
  </g>
  <g fill="#fff" text-anchor="middle" font-family="Verdana,DejaVu Sans,sans-serif" font-size="11">
    <text x="{left / 2}" y="14">{label}</text>
    <text x="{left + right / 2}" y="14">{value}</text>
  </g>
</svg>
"""


def main():
    folder = Path(sys.argv[1])
    repo = os.environ["GITHUB_REPOSITORY"]
    values = {
        "downloads": count_downloads(repo),
        "stars": ask_github(f"repos/{repo}")["stargazers_count"],
    }
    for name, value in values.items():
        (folder / f"{name}.svg").write_text(badge(name, str(value)), encoding="utf-8")
        print(f"{name}: {value}")


if __name__ == "__main__":
    main()
