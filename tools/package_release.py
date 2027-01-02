#!/usr/bin/env python3
"""Build the Windows download of RVox: one zip with the program, the manual and the licences.

    python tools/package_release.py            # writes dist/rvox-<version>-windows-x64.zip

Run it from the repository root on Windows, with the Rust toolchain installed.

What it does:
1. Builds `rvox.exe` in `target/dist` (not the normal `target`), with the C runtime linked
   in (no Visual C++ redistributable is necessary on the user's computer), without debug
   data, and with the folder names of this computer removed from the program file.
2. Writes `rvox.pdb`, the names of the functions of the program (the public symbols only),
   which the crash report in the run log needs to give a readable call stack; folder and user
   names in it are overwritten. Checks that both files hold no folder name of this computer
   and no user name.
3. Collects the licence texts of all third-party crates into THIRD-PARTY-LICENSES.txt.
4. Copies the manual (`index.html`, pictures, videos, audio) into `manual/` next to the program:
   that is where the "i" buttons of the program look for it.
5. Writes the zip and prints its SHA-256 sum.
6. Writes `changes.json` (a copy of `docs/changes.json`) and the text of the release next to
   the zip. Attach `changes.json` to the release: the update window of older programs shows it.
   The script stops at the start when `docs/changes.json` has no entry for the version.
"""
import hashlib
import json
import os
import shutil
import subprocess
import sys
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DIST = ROOT / "dist"
CHANGES = ROOT / "docs" / "changes.json"
TARGET = ROOT / "target" / "dist"
START = """RVox {version} for Windows (64-bit)
===================================

Start:      double-click rvox.exe
            or drag a dataset folder onto rvox.exe
Open data:  File > Open folder (Ctrl+O), or drag a folder onto the window
Manual:     manual\\index.html (the "i" buttons in the program open it at the right topic)
            Tutorials with videos are in chapter 8.

You need Windows 10 or later (64-bit) and a graphics card with a Vulkan or DirectX 12 driver.
Integrated graphics (for example Intel) is sufficient; a discrete graphics card is
recommended for large scans.
There is nothing to install. Keep rvox.exe and the folder "manual" together.

Updates:    RVox looks for a new version once a day and asks you before it changes anything.
            Help > Check for updates... asks at once.
Go back:    Help > Go back to the previous version... undoes the last update.
            If a new version does not start: open the folder versions\\previous, start
            rvox.exe there and click "Make it current".
Turn off:   put an empty file no-updates.txt next to rvox.exe.

The program is not signed. Windows can show "Windows protected your PC" at the first
start: click "More info", then "Run anyway".

RVox keeps a cache of loaded volumes and one log file for each run in %LOCALAPPDATA%\\rvox.
Logs older than 7 days are deleted. Help > Save a report... makes one zip file to send for help.
rvox.pdb holds the function names for the crash report: keep it next to rvox.exe.
Tools > Clear volume cache frees the disk space.

Source code, problems and questions: https://github.com/Daniel-Waiger/rvox
Licence: MIT (LICENSE.txt). Licences of the libraries in the program: THIRD-PARTY-LICENSES.txt.
"""


def run(cmd, **kw):
    print(">", " ".join(str(c) for c in cmd))
    return subprocess.run(cmd, check=True, cwd=ROOT, **kw)


def home_dirs():
    """Folders of this computer that the compiler would write into the program file."""
    home = Path.home()
    cargo = Path(os.environ.get("CARGO_HOME", home / ".cargo"))
    rustup = Path(os.environ.get("RUSTUP_HOME", home / ".rustup"))
    return [(cargo, "cargo"), (rustup, "rustup"), (ROOT, "rvox"), (home, "home")]


def build():
    flags = ["-C", "target-feature=+crt-static"]
    for path, name in home_dirs():
        flags.append(f"--remap-path-prefix={path}={name}")
    env = dict(os.environ)
    env["RUSTFLAGS"] = " ".join(flags)
    env["CARGO_PROFILE_RELEASE_DEBUG"] = "false"
    # The linker writes the symbol file only when the program is not stripped.
    env["CARGO_PROFILE_RELEASE_STRIP"] = "none"
    env["CARGO_TARGET_DIR"] = str(TARGET)
    pdb = TARGET / "public.pdb"
    link = ["-C", f"link-arg=/PDBSTRIPPED:{pdb}", "-C", "link-arg=/PDBALTPATH:rvox.pdb"]
    run(["cargo", "rustc", "--release", "-p", "rvox-app", "--bin", "rvox", "--locked", "--", *link], env=env)
    exe = TARGET / "release" / "rvox.exe"
    if not exe.exists() or not pdb.exists():
        sys.exit(f"{exe} and {pdb} were not both built")
    return exe, pdb


def overwrite_local_names(data):
    """The symbol file names the object files of the build. Overwrite the folders and the user
    name of this computer with the same number of bytes, so that the file stays valid."""
    data = bytearray(data)
    words = {str(Path.home()), Path.home().name, str(ROOT)}
    words |= {str(path) for path, _ in home_dirs()}
    words |= {w.replace("\\", "/") for w in words}
    for w in sorted(words, key=len, reverse=True):
        if len(w) < 4:
            continue
        for enc in ("utf-8", "utf-16-le"):
            word = w.lower().encode(enc)
            low = bytes(data).lower()
            at = low.find(word)
            while at >= 0:
                data[at : at + len(word)] = b"_" * len(word)
                at = low.find(word, at + len(word))
    return bytes(data)


def check_no_local_paths(exe):
    data = exe.read_bytes()
    words = {str(Path.home()), Path.home().name, str(ROOT)}
    words |= {w.replace("\\", "/") for w in words}
    found = []
    for w in sorted(words):
        if len(w) < 4:
            continue
        for enc in ("utf-8", "utf-16-le"):
            if w.lower().encode(enc) in data.lower():
                found.append(f"{w!r} ({enc})")
    if found:
        sys.exit(f"{exe.name} holds names of this computer: " + ", ".join(found))
    print(f"{exe.name}: no folder or user name of this computer,", len(data) // 1024, "KB")


def changes_entry(ver, path=CHANGES):
    """The entry of `docs/changes.json` for this version; stops when there is none."""
    data = json.loads(Path(path).read_text(encoding="utf-8"))
    for entry in data.get("versions", []):
        if entry.get("version") == ver and entry.get("items"):
            return entry
    sys.exit(f"docs/changes.json has no entry for version {ver}. Write what is new in it, then run this script again.")


def release_notes(ver, entry):
    """The text of the release: the "New in" list, one line for each item."""
    lines = [f"## New in {ver}", ""]
    for item in entry["items"]:
        lines.append(f"- {item['title']}. {' '.join(item.get('text', []))}".rstrip())
    return "\n".join(lines) + "\n"


def write_release_files(ver, entry, dist, path=CHANGES):
    """`changes.json` and the release text, for the upload with the zip."""
    dist.mkdir(parents=True, exist_ok=True)
    shutil.copy2(path, dist / "changes.json")
    notes = dist / f"release-notes-{ver}.md"
    notes.write_text(release_notes(ver, entry), encoding="utf-8")
    return dist / "changes.json", notes


def version():
    meta = json.loads(subprocess.run(["cargo", "metadata", "--format-version", "1", "--no-deps"], check=True, cwd=ROOT, capture_output=True, text=True).stdout)
    return next(p["version"] for p in meta["packages"] if p["name"] == "rvox-app")


def third_party(out):
    """Licence texts of the crates that are linked into the Windows program."""
    meta = json.loads(
        subprocess.run(
            ["cargo", "metadata", "--format-version", "1", "--filter-platform", "x86_64-pc-windows-msvc", "--locked"], check=True, cwd=ROOT, capture_output=True, text=True
        ).stdout
    )
    packages = {p["id"]: p for p in meta["packages"]}
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    root = next(p["id"] for p in meta["packages"] if p["name"] == "rvox-app")
    # Normal and build dependencies only: test-only crates are not in the program.
    seen, todo = set(), [root]
    while todo:
        pid = todo.pop()
        if pid in seen:
            continue
        seen.add(pid)
        for dep in nodes[pid]["deps"]:
            if any(k["kind"] in (None, "build") for k in dep["dep_kinds"]):
                todo.append(dep["pkg"])
    third = sorted((packages[i] for i in seen if packages[i]["source"] is not None), key=lambda p: (p["name"].lower(), p["version"]))
    lines = [
        "Third-party software in RVox",
        "============================",
        "",
        "rvox.exe contains the open-source libraries (Rust crates) below. Each entry gives the",
        "name, the version, the licence and the home of the source code, then the licence",
        "texts that the library ships. The user-interface library egui also contains fonts:",
        "Ubuntu Light (Ubuntu Font Licence 1.0), Hack (MIT), Noto Emoji (SIL Open Font",
        "Licence 1.1) and emoji-icon-font (MIT); their texts are in the egui entries.",
        "",
        f"{len(third)} libraries.",
        "",
    ]
    missing = []
    for p in third:
        lines += ["=" * 78, f"{p['name']} {p['version']}", f"Licence: {p.get('license') or 'see the files below'}", f"Source:  {p.get('repository') or p.get('homepage') or 'https://crates.io/crates/' + p['name']}", ""]
        folder = Path(p["manifest_path"]).parent
        files = sorted(f for f in folder.iterdir() if f.is_file() and f.name.lower().startswith(("license", "licence", "copying", "notice", "unlicense", "ofl", "ufl")))
        if p.get("license_file"):
            lf = folder / p["license_file"]
            if lf.exists() and lf not in files:
                files.append(lf)
        if not files:
            missing.append(f"{p['name']} {p['version']} ({p.get('license')})")
            lines += ["(This library ships no licence file. Its licence is named above;", " the standard text of that licence applies.)", ""]
        for f in files:
            lines += [f"--- {f.name} ---", f.read_text(encoding="utf-8", errors="replace").strip(), ""]
    # Published code of others that parts of our source follow.
    lines += [(ROOT / "THIRD-PARTY-LICENSES").read_text(encoding="utf-8").strip(), ""]
    out.write_text("\n".join(lines) + "\n", encoding="utf-8")
    print(out.name, len(third), "libraries,", out.stat().st_size // 1024, "KB;", len(missing), "without a licence file")
    return missing


def main():
    ver = version()
    entry = changes_entry(ver)  # before the long build
    exe, symbols = build()
    check_no_local_paths(exe)
    stage = DIST / f"rvox-{ver}-windows-x64"
    if stage.exists():
        shutil.rmtree(stage)
    (stage / "manual").mkdir(parents=True)
    shutil.copy2(exe, stage / "rvox.exe")
    (stage / "rvox.pdb").write_bytes(overwrite_local_names(symbols.read_bytes()))
    check_no_local_paths(stage / "rvox.pdb")
    shutil.copy2(ROOT / "LICENSE", stage / "LICENSE.txt")
    (stage / "START HERE.txt").write_text(START.format(version=ver).replace("\n", "\r\n"), encoding="utf-8", newline="")
    third_party(stage / "THIRD-PARTY-LICENSES.txt")
    man = ROOT / "docs" / "manual"
    run([sys.executable, str(man / "build_html.py"), "--check"])
    shutil.copy2(man / "index.html", stage / "manual" / "index.html")
    for sub in ("img", "video", "audio"):
        shutil.copytree(man / sub, stage / "manual" / sub)
    zip_path = DIST / f"{stage.name}.zip"
    if zip_path.exists():
        zip_path.unlink()
    with zipfile.ZipFile(zip_path, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as z:
        for f in sorted(stage.rglob("*")):
            if f.is_file():
                z.write(f, Path(stage.name) / f.relative_to(stage))
    digest = hashlib.sha256(zip_path.read_bytes()).hexdigest()
    print(f"{zip_path.relative_to(ROOT)}  {zip_path.stat().st_size / 1e6:.1f} MB")
    print("SHA-256:", digest)
    changes, notes = write_release_files(ver, entry, DIST)
    print("To publish:")
    print(f"  gh release create v{ver} {zip_path.relative_to(ROOT)} {changes.relative_to(ROOT)} --notes-file {notes.relative_to(ROOT)}")
    print("Add the other parts of the release text (download, needs, limits) below the list.")


if __name__ == "__main__":
    main()
