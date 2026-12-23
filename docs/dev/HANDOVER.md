# RVox handover

Status on 2026-12-22. Read this first when you take over the project or start a new
working session. It says what exists, how to check it, the rules that are in force, and
what is open.

## 1. What RVox is

- A GPU volume viewer for micro-CT reconstructions, written in Rust. It replaces Bruker
  CTvox for the users of an imaging core facility, after repeated "CTvox does not show my
  data" complaints.
- Priorities, in the owner's words: load datasets "rocket fast", then reliability with
  clear error messages.
- Target machine: Windows Server 2019, 2 x NVIDIA RTX A6000, used over Remote Desktop.
- Repository: `github.com/Daniel-Waiger/rvox`, branch `main`. Licence: MIT. The repository is
  PUBLIC since 2026-12-22: each push is visible to all.
- No file in the repository depends on the place of the working copy, and no file names
  a folder of one machine or a person. Keep it so: the repository is made for the public.

## 2. What it does today

| Area | State |
|---|---|
| Loading | SkyScan folders (BMP, TIFF, PNG, JPEG), preview pass, parallel decode, decimation, memory-mapped cache (`%LOCALAPPDATA%\rvox\cache`) |
| 3D view | Ray marching: composite, MIP, MinIP, average, isosurface. Clip box, Shift + drag on a box face carves into the volume |
| Colour | Transfer-function editor with histogram, presets, CTvox `.tf` import |
| Movies | Flight recorder with key frames, export to MP4 (H.264, Media Foundation), AVI, image sequence; "Play in web browser" |
| Slice view | XY / XZ / YZ / Ortho (linked crosshair), intensity window |
| Measure | Line, freehand, polygon, magic wand (with a Smoothing option for noisy data); shared labels with colours, rename, merge, per-label totals and a volume estimate; CSV / TSV |
| Help | 239 help topics: tooltips (3 lines at most, placed outside the panel) and "i" buttons that open the manual at the topic |
| Manual | `docs/manual`: 8 chapters in Simplified Technical English, about 170 pictures, 3 tutorials, 3 tutorial videos, single-page `index.html` with a search bar |

## 3. Where things are

- `DESIGN.md`: architecture, crate table, conventions. Read it before you change code.
- `crates/rvox-core`: shared types. Treat it as a contract: change it yourself, not in a
  parallel branch.
- `crates/rvox-measure/src/model.rs`: the measuring model, also a contract.
- `crates/rvox-ui-help`: help topics. A topic id is also a manual anchor.
- `crates/rvox-app`: the program. `app.rs` (window and panels), `slicetab.rs` (Slice view
  state, no GUI), `sections.rs` (coloured sections), `app/tour/` (tour engine),
  `manual.rs` (finds the manual for the "i" buttons).
- `docs/manual`: chapters `01-…` to `08-…`, `STYLE.md` (writing rules), `build_html.py`
  (makes and checks `index.html`), `img/`, `video/`, `tours/` (the scripts that make the
  pictures and videos).
- `docs/dev/tour-scripting.md`: the tour language. `docs/dev/help-topics.md`: topic list.

## 4. Build, test, run

```
cargo build --release -p rvox-app          # target/release/rvox.exe
python tools/package_release.py            # dist/rvox-<version>-windows-x64.zip (the download)
cargo test --workspace                     # 476 tests on 2026-12-22
cargo clippy --workspace --all-targets     # must give 0 warnings
python docs/manual/build_html.py --check   # must give "0 problem(s)"
python docs/manual/tours/check_tutorials.py
```

- Rust 1.100 (edition 2024) is installed per user with rustup. wgpu 30, egui 0.38.
- Hidden command-line flags for tests and pictures: `--phantom N`, `--tab`, `--plane`,
  `--demo-measurements`, `--sections`, `--hover`, `--screenshot-and-exit`, `--tour`,
  `--tour-out`, `--tour-check`. See `crates/rvox-app/src/cli.rs`.
- Tours drive the real program with injected mouse and keyboard events:
  `rvox --tour script.tour --tour-out folder`. `rvox annotate` adds numbered pointers,
  `rvox compose` makes before / after pictures, `record start … quality=` makes MP4.
- To make the pictures of one manual chapter again: `bash docs/manual/tours/NN/make.sh`.
  Run it from the repository root. Set `RVOX` to the current `target/release/rvox.exe`
  (the default of some scripts is `rvox` on the PATH) and `RAW` to a scratch folder. `tours/08/make.sh`
  records all three videos; to make one again, run its tour by hand.
- The search bar of the manual is the `JS` text in `build_html.py`. It runs in the browser
  on the text of the page. `index.html?q=words` opens the page with a search.
- Magic wand smoothing: `crates/rvox-measure/src/smooth.rs` (box mean, two passes), used
  by `wand.rs` for the comparison only. Statistics always use the raw pixels.

## 5. Rules in force

1. **Commit and push each change as it is made.** One change, one commit.
2. **No Bruker files in the repository.** Tests use synthetic `.tf` data. Real CTvox
   files are read only through the environment variable `RVOX_CTVOX_TF_DIR`.
3. **The example dataset is read only.** Its folder is given by the environment variable
   `RVOX_EXAMPLE_DATA` (tour scripts say `open ${RVOX_EXAMPLE_DATA}`); never write the real
   folder name, a user name or the name of a person into a file. Do not write into its folder. Do not state a
   species and do not name anatomy in the manual or the videos.
4. **Do not stop an `rvox.exe` that you did not start.** The owner frequently has RVox
   open. If a release build cannot replace the file, rename the running file to
   `rvox-previous.exe`.
5. **Do not clear the volume cache** unless the owner asks. It held about 31 GB.
6. **Manual text obeys `docs/manual/STYLE.md`:** "In short" then "Details" for each tool,
   small pictures with numbered pointers, a before / after pair for each control that
   changes the picture.
7. **Each new control gets a help topic** (tooltip of 3 lines at most) and a manual
   section with the same anchor. `build_html.py --check` enforces this.
8. **Drive new interface parts with a tour before you call them done.** The tours found
   about 20 defects that the unit tests did not find.
9. Reports to the owner: one consolidated list of bullets for each milestone.

## 6. Working pattern that held up

1. Write the shared contract first (core types, model, help topics, style rules).
2. Give independent parts to agents in separate git worktrees (`../rvox-wt/<name>`).
3. Merge, run the four checks of section 4, look at the pictures, correct the defects.
4. Do a consistency pass on the manual after each change of the program.

## 7. Known limits (all stated in the manual)

- Minimum-intensity mode shows nothing when there is air around the specimen.
- Measurement ids are not used again after Clear.
- A fixed decimation step that is too large gives only a warning.
- Slice view and the Bottom view of the 3D tab show the same orientation.
- Diagnostics shows "Memory: unknown" on Windows. The user name is visible in the paths
  of Diagnostics and Log.
- The Export window opens at the top left. `render` always draws the overlays.
- AVI files have a limit of 1.9 GB. The intensity window is shared by the two tabs.

## 8. Not tested

- Windows file dialogs, the clipboard, and the browser start of the "i" button. Tours
  cannot drive them.
- Load speed from a cold disk or a network share. All speed numbers come from files that
  were in the file cache of the operating system.
- Most of the manual text and pictures were made by agents and only spot-checked.

## 9. Open items

| Item | State |
|---|---|
| Magic wand | The Smoothing option is done. The wand still has one symmetric Tolerance: a structure that is brighter in one part gets holes there or needs a tolerance that lets the region flow out. A lower and an upper limit, and a live preview under the pointer, are possible next steps. Not requested |
| Chapter 6 and 8 make scripts | `tours/08/make.sh` cannot make only one tutorial again. A parameter for that is not written |
| Licence | MIT was selected without a decision from the owner. Confirm |
| Ids after Clear | Owner to decide if ids start again at 1 |
| NVIDIA driver update | Proposed for the original CTvox failures. Not done |
| Windows Media Player | Cannot play any video in the Remote Desktop session. Cause not found. RVox has "Play in web browser" as the workaround |
| History | The commits before the anonymous version hold the old folder names and the e-mail address of the author. The owner decides if the history is made new before the repository becomes public |

## 10. Last work completed (2026-12-22)

1. Smoothing option for the magic wand (0 to 10 px, start value 0 = off), with a
   status-bar hint when an outline is ragged and Smoothing is off.
2. The option is in the manual (chapter 6 section "Smoothing", tutorial 2) and in
   tutorial video 2, which was recorded again.
3. Search bar in the single-page manual, described in chapter 1 "Search the manual".

4. The README hero shows the front of the specimen (`docs/img/make_images.py --hero-only`
   makes it and the link-preview card `docs/img/social-preview.png`; `--card-only` makes
   only the card, from `hero.png` and `icon.png`, without the dataset). The card must be
   uploaded by hand: GitHub, Settings, General, Social preview. A link shows it to other
   people only when the repository is public.
5. A 30-second intro video for social media: `docs/video/rvox-intro.mp4`, made by
   `docs/dev/tours/intro.tour`. New tour commands for such videos: `text-scale` and `panels`.
6. The slogan is "Fast GPU viewer for CT data" (the owner removed "micro"). The About
   window, the command-line help and the repository description say "CT" too.
7. Anonymous files: the dataset folder is `${RVOX_EXAMPLE_DATA}` in all scripts, and the
   pictures of the recent-files menu and the Log window show a neutral folder.

8. The README plays the intro as an animated WebP picture (`docs/video/rvox-intro.webp`,
   made by `docs/video/make_webp.py`), because GitHub does not play a video file of the
   repository in a README.

9. Release v0.1.0 on GitHub with the Windows download (program, manual, licences), made by
   `tools/package_release.py`. The script builds without the folder names of the build
   computer in the program file and stops if it finds one. To publish a new version:
   change `version` in `Cargo.toml`, run the script, then `gh release create v<version>`
   with the zip.

10. Program icon: a cylindrical sample with a carved wedge (the owner chose it from seven
    CT concepts). `tools/make_icon.py` draws `crates/rvox-app/assets/rvox.ico`,
    `icon-256.png` and `docs/img/icon.png`. `crates/rvox-app/build.rs` puts the `.ico` and
    the version information into `rvox.exe` (crate `winresource`, needs `rc.exe` from the
    Windows SDK; without it the build continues with a warning). `app::window_icon()` sets
    the title-bar and taskbar picture. The download of release v0.1.0 was made before the
    icon and does not have it; release v0.1.1 has the icon.

No work is in progress. Update this section when you start or complete work.
