# RVox handover

For the work after the 0.4.0 release, see [Codex work on masked analysis](CODEX-MASK.md).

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
| Analysis | Project with scans in groups, classifier trained with a brush (GPU, CPU fallback), particle count from the classifier or by picking in the 3D view, review, group comparison with rank tests. See section 13 |
| Help | 417 help topics: tooltips (3 lines at most, placed outside the panel) and "i" buttons that open the manual at the topic |
| Manual | `docs/manual`: 9 chapters in Simplified Technical English, about 170 pictures, 3 tutorials, 3 tutorial videos, single-page `index.html` with a search bar |

## 3. Where things are

- `DESIGN.md`: architecture, crate table, conventions. Read it before you change code.
- `crates/rvox-core`: shared types. Treat it as a contract: change it yourself, not in a
  parallel branch.
- `crates/rvox-measure/src/model.rs`: the measuring model, also a contract.
- `crates/rvox-ui-help`: help topics. A topic id is also a manual anchor.
- `crates/rvox-app`: the program. `app.rs` (window), `app/side.rs` (side panels of the tabs 3D
  view and Slices), `app/analysis/steps.rs` (the Analysis tab), `slicetab.rs` (state of the
  slices, no GUI), `sections.rs` (coloured sections, groups, steps), `palette.rs` (all colours),
  `tools.rs` and `app/tool_rules.rs` (which tool has the mouse), `app/tour/` (tour engine),
  `manual.rs` (finds the manual for the "i" buttons).
- `docs/manual`: chapters `01-…` to `08-…`, `STYLE.md` (writing rules), `build_html.py`
  (makes and checks `index.html`), `img/`, `video/`, `tours/` (the scripts that make the
  pictures and videos).
- `docs/dev/tour-scripting.md`: the tour language. `docs/dev/help-topics.md`: topic list.

## 4. Build, test, run

```
cargo build --release -p rvox-app          # target/release/rvox.exe
python tools/package_release.py            # dist/rvox-<version>-windows-x64.zip (the download)
cargo test --workspace                     # 1078 passed on 2026-12-25 (Linux, see section 13)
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
9. Reports to the owner: one consolidated report for each milestone, in bullets and short
   paragraphs, at the END of the run. No interim reports, status tables or partial results
   during the run (the owner repeated this on 2026-12-25).

10. **No words of one use case in the software** (the owner, 2026-12-25): interface text,
    help, manual, code names, comments and tests say particle, grain, object, specimen,
    region, fibre. Not the name of what one study counts or of what it scans. Names that a
    user types (labels, classes, regions, project names) are the user's own.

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

After this, sections 11 to 13 were done and merged into `main` on 2026-12-25 (pull request 1).
No work is in progress. Update this section when you start or complete work.

## 11. Analysis tools, first part (2026-12-25)

Merged into `main` with pull request 1. Version 0.2.0 (2026-12-26) is the first with these parts. The owner asked for analysis tools: voxel classification like a
pixel classifier with brush labels (GPU first, CPU fallback), an analysis project that holds
many scans in groups, particle counting on a specimen with a wand in the 3-D view, group
comparison, a resolution calculator, and control of the light in the 3-D view.

What exists:

| Part | Where | State |
|---|---|---|
| Shared types and exact definitions | `rvox-core/src/analysis.rs` | Done. The contract of all analysis crates |
| Features, CPU and GPU | `rvox-features`, `rvox-features-gpu` | Library, tested. The GPU gives the CPU numbers to 1e-3 |
| Random forest, CPU and GPU | `rvox-forest`, `rvox-forest-gpu` | Library, tested. Training is on the CPU only |
| Labels, objects, picking, project, statistics | `rvox-labels`, `rvox-objects`, `rvox-pick`, `rvox-project`, `rvox-stats` | Libraries, tested |
| Light: intensity, drag with `L`, light ball, specimen-fixed light, point light | `rvox-render`, `rvox-ui-panels/src/light.rs`, `rvox-app` | In the program. Help topics, manual text, tour command `light`, `--light`, `--light-intensity` |
| Screens of the analysis tools | `rvox-app/src/app/analysis/` | In the program, see section 13 |

Checks that were run, and their limits:

- `cargo test --workspace --no-fail-fast`: 906 passed, 2 failed. The 2 failures are in
  `rvox-app` and only on Linux (`player::tests::page_embeds_the_movie_and_escapes_names`,
  `app::tour::capture::tests::recorder_reorders_frames`); they failed before this work too.
- The work was done on Linux without a GPU and without a display. `rvox-app` compiles there
  only with the `x11` feature of `eframe` added in the workspace `Cargo.toml`; this change
  is NOT committed.
- GPU tests ran on Mesa lavapipe (a software Vulkan driver; point `VK_DRIVER_FILES` at its
  `.json` file). All GPU tests passed there, the new light test of `rvox-render` too.
  NOTHING ran on a real GPU, on DirectX 12 or on Windows. Speed is not measured.
- `rvox-forest-gpu/tests/pipeline.rs`: features and forest on the GPU give the same class
  as the CPU for every voxel of the phantom tiles.
- `rvox-objects/tests/count_particles.rs`: the CPU chain (labels, training, classification,
  split, measurement, rules) counts 15 of 15 particles on a synthetic specimen.
- The light was seen only in pictures made by `rvox demo --light ...` on lavapipe. The
  panel, the light ball and the `L` drag were never seen on a screen. Rule 8 (drive new
  interface parts with a tour) is NOT yet satisfied for them.
- `python docs/manual/build_html.py --check`: 0 problems, 247 help topics. The pictures of
  the new light controls are missing; `img/02/render-section.png` and
  `img/07/mouse-controls.png` are out of date.

Known limits and open decisions:

- Tiles go to the GPU in the bit depth of the scan (`compute_raw`, 1 or 2 bytes per voxel).
  The GPU turns them into floats with a table that the CPU fills, so its input is bit for
  bit that of the CPU path.
- The halo of a tile grows with the largest feature scale. Large scales should be computed
  on a smaller copy of the volume. Not written.
- The CPU forest classifies about 0.3 million voxels per second on 4 cores (measured once,
  on random values). A whole scan needs the GPU.
- Out-of-bag accuracy is optimistic for voxel labels. A held-out scan is the honest test.
- The 3-D wand starts at the brightest voxel behind the surface hit (`pick_peak`). The first
  version started at the hit and selected only the rim of an object.
- The watershed split needs a depth limit below about a quarter of the particle radius.
  Particles of 7 voxels across leave less than half a voxel of depth.
- The sphericity estimate is too high for boxy shapes (a 3 x 3 x 30 rod gets 0.80). Elongation
  catches rods.
- Rank tests give an exact p-value (every arrangement counted) up to 2 million arrangements,
  with equal values too. Larger cases use the normal or the chi-square approximation; the
  result says which. Small groups limit the p-value itself: 3 against 3 cannot go below 0.1.
- A key frame stores the light (`Keyframe::lighting`) and the light is interpolated in playback and in movie export. A key frame of an older project file, and a turntable, have no light and leave it as it is. Not seen on a screen.
- The object step runs in blocks (`rvox_objects::objects_tiled`): blocks overlap, an object
  belongs to the block of its first voxel, an object too large for the overlap is found whole
  and processed alone, one too large for the memory limit is reported as pieces. The result
  equals the untiled result (`tests/tiled.rs`, `tests/tiled_fuzz.rs`). Speed and memory on a
  real scan are not measured. An id volume of the objects is not written.
- `docs/dev/analysis-math.md` lists every formula with its place in the code.

## 12. Software updates (2026-12-25, merged)

- `rvox-update` and `rvox-app/src/update.rs`: the program looks at the GitHub releases at
  most once a day (not on a shared folder it cannot write to, not with `no-updates.txt` next
  to the program, not with `RVOX_NO_UPDATE`), shows the changes of each version
  (`docs/changes.json`, the single source of the bulletins), and can update, skip a version
  and go back. Help menu: Check for updates, What's new, Go back to the previous version.
  Command line: `rvox update check | install | revert | status`.
- An update keeps the version before in `versions/previous`. Going back swaps the two. When
  a new version does not start, the user starts `versions\previous\rvox.exe`.
- A download is installed only when its size and SHA-256 are those of the release list, from
  `https` on four GitHub hosts. There is NO code signature: trust rests on HTTPS to GitHub
  and on the owner's GitHub account.
- Checked: `cargo test -p rvox-update --test live -- --ignored` reads the real release list
  and downloads, checks and unpacks the real 0.1.1 zip (run once on Linux, through a proxy).
- NOT checked: the window (never seen; rule 8 is not satisfied), anything on Windows (the
  swap of a running `rvox.exe`, the certificate store, a facility proxy, antivirus), and
  `tools/package_release.py` (only compiled and dry-run).
- `.github/workflows/release.yml` (since 0.2.0): when `Cargo.toml` changes on `main` and its
  version has no release, a Windows runner runs `tools/package_release.py` and makes a DRAFT
  release with the zip and `changes.json`. A person starts the program from the draft once
  and clicks "Publish release". A failed build leaves the end of its log as a comment on
  the commit. The workflow runs no tests.
- To release: write the entry of the version in `docs/changes.json` (title of 60 characters,
  1 to 3 lines of 100), set `version` in `Cargo.toml`, run the package script, upload the
  zip AND `changes.json` as assets. Version 0.1.x has no updater: its users download 0.2.0
  by hand once.
- New crates: `ureq` (rustls, platform certificate store), `rustls` with `ring`, `sha2`, `zip`.

## 13. Analysis screens (2026-12-25, merged)

What a user can do now (manual chapter 9, `docs/manual/09-analysis.md`):

- **Project** menu: new project (with the resolution calculator), open, close, add scans.
  A panel at the left lists the scans by group; the **Datasets** tab is the table.
- **Slice view** tab: sections Classifier, Features, Training. Paint classes with a brush,
  the classifier trains after each stroke and colours the slice; save as a new version.
- **3D view** tab: sections Pick, Count, Review. Wand and spray in the 3-D view, "Find all
  like these", count from the classifier result, size limits on a histogram, review queue,
  "I checked this count", save and export.
- **Compare** tab: dot plot by group, rank test, pair table, export with the origin of the
  numbers.
- **Run on all** on the Datasets tab: counts scan after scan in one background thread with
  the classifier in use and the same size limits, stores each result, shows progress, can
  be cancelled; a scan that fails does not stop the run (`batch.rs`).

Where the code is:

| Part | Where |
|---|---|
| State of the open project for the screens | `rvox-workspace` |
| Training session and prediction (GPU or CPU) | `rvox-train` |
| Count, picker, object table, result files | `rvox-count` |
| Panels (no files, no GPU) | `rvox-ui-analysis` |
| Join to the window | `rvox-app/src/app/analysis/`: `mod.rs` (shared state), `project.rs`, `train.rs`, `count.rs`, `compare.rs`, `batch.rs`; hooks in `app.rs` are marked `analysis::` |
| Label overlay in the 3-D picture | `rvox-render` (`set_overlay`, `update_overlay`) |
| Overlay pictures and brush on a slice | `rvox-ui-slice` (`show_painted`) |

How to try it without data:

```
cargo run -p rvox-app --example make_analysis_demo -- <folder>   # 12 small scans, groups A B C
RVOX_ANALYSIS_PROJECT=<folder>/demo.rvoxproj rvox                # opens the project at start
rvox --tour docs/dev/tours/analysis-train.tour --tour-out <out>  # also -project, -count, -compare
```

On Linux without a monitor the window ran under `xvfb-run` with Mesa lavapipe
(`VK_DRIVER_FILES`), the local `x11` feature of `eframe` (not committed), and the packages
`libxkbcommon-x11-0` and `libxcb-xkb1`.

Checks that were run:

- `cargo test --workspace --no-fail-fast` with lavapipe: 1078 passed, 2 failed, 13 ignored.
  The 2 failures are the Linux-only ones named in section 11.
- `cargo clippy --workspace --all-targets`: only the old Linux-only warnings of `rvox-export`.
- Tours `docs/dev/tours/analysis-{project,train,count,compare,runall}.tour` ran to the end
  on the virtual display and their pictures were looked at. After "Run on all" the 12 demo
  scans had the counts of the generator (11, 12, 14, 12, 7, 6, 7, 5, 3, 1, 1, 2).
- An end-to-end tour by the lead (open a scan without result, add a class, paint three
  classes, save version 2, count from the classifier, save, look at Compare and Datasets)
  gave the 1 particle that the demo scan holds, after the specimen class was also painted
  near its border. With labels in the middle of the specimen only, its border was classed
  as particle and the count was 23. This is how such a classifier behaves, not a defect,
  but a user must know it: paint the borders too.
- `build_html.py --check`: 0 problems, 417 help topics, 9 chapters.

NOT checked: a real GPU, DirectX 12, Windows, the native file dialogs, real scans (speed,
memory, tiles larger than the test volumes), two programs on one project.

Open, in the order of use:

- The classifier sees the stored grey values (no window fitted to a scan, see
  `feature_window`): the scans of a project must have the same grey scale. A window fitted
  to each scan (0.1 to 99.9 percent) was tried first; it cut sparse bright particles down
  to the specimen grey and they were lost. Nothing in the program checks that the grey
  scales of the scans agree.
- During "Run on all" the Slice tab can still train and predict on the GPU. Picks that are
  not saved on a scan of the run are dropped when its turn comes.
- A classifier must be SAVED before it can count; without a project a classifier count is
  not possible (picking works without a project).
- With a classifier in use, the Compare tab leaves out scans that have only a picked count.
- "Find all like these" searches the whole scan, also parts that the clipping hides.
- No rename or delete of groups and factors. No control for the shape rules.
- The project lock of `rvox-project` is not taken by the program.
- No regions of a specimen (the column Region is empty). No export of an object-id volume.
- The label overlay of the 3-D view is uploaded on the window thread.
- The pictures of chapter 9 come from the tours in `docs/dev/tours/analysis-*.tour`
  (`shot m09-...`); `docs/manual/tours/09.sh` collects them.
- Rule 10: tests, comments, tours and docs/dev use neutral words. Two transfer-function presets
  still have the names "Bone" and "Soft tissue": users type them, so the owner decides.

## 14. Website (2026-12-26)

- `site/` holds a static website without a framework: `build.py` (the generator and the link
  check), `template.html`, `assets/` (stylesheets, scripts, self-hosted IBM Plex fonts under
  the OFL), `pages/` (hand-written pages), `gen/` (the manual chapters from `docs/manual/*.md`
  and the changes from `docs/changes.json`). `site/README.md` says how to build and extend it.
  Pictures and videos are taken from `docs/` at build time; `site/_out` is not committed.
- Pages: Home, 3D view, Slices, Analysis, Tutorials, Manual (start page, 9 chapter pages, a
  search over all chapters), Changes, Developers (with the limits), a page for missing addresses.
- Design, decided with the owner from two mock-ups: one layout, two looks. Light = concrete
  grey, dark = slate grey; the visitor's system picks and a switch in the header overrides.
  Thin condensed headlines, monospaced labels, pictures as figures with captions. Each area
  has the colour of its section in the program. The home page plays the intro video without
  sound, not for visitors who asked for less motion or to save data.
- Wording rule of the owner (2026-12-26): the pages do not name a scanner maker or product.
  One sentence says that the program was tested with Bruker SkyScan data and log files so far
  (closing line of Home, Limits of Developers, README). The program itself says "Import .tf".
- Publishing: `.github/workflows/pages.yml` builds with `site/build.py --check` and deploys
  to GitHub Pages (https://daniel-waiger.github.io/rvox/). The owner switches Pages on once:
  Settings, Pages, Source = "GitHub Actions". The workflow has NOT run yet.
- Checked: `site/build.py --check` (18 pages, 0 problems); every page looked at in a headless
  browser in both looks at 1440 px and at 390 px, no sideways scrolling; the manual search
  tested over `file://`. NOT checked: Firefox, Safari, a real phone, the published address.
- Screenshots and videos were recorded before the wording rule: some show the old button
  "Import CTvox .tf" and the file name of the example dataset. `img/09/compare.png` shows
  "Program: RVox 0.1.1". They can be made again only with the real dataset on Windows.
- To change the look: `site/assets/site.css` (variables at the top). To change a text: the
  page in `site/pages/`, or the Markdown chapter for manual text.


## 15. Work on Windows after the cloud sessions (2026-12-27 and 2026-12-28)

**Releases.** 0.2.0 and 0.2.1 are published. 0.3.0 is a DRAFT (version set, change list
written); the owner decides when to publish. The in-program updater was used for real once
(0.2.0 to 0.2.1 on Windows): it worked, and revert was available.

**Added since 0.2.0** (each with tests, help topics, chapter 9 text and a tour in
`docs/dev/tours/analysis-*.tour`):
- Training: Live update is a toggle and training starts only on a click (rule of the owner;
  never start a training silently). Wipe line. Honest checks (`rvox-train/src/check.rs`):
  held-out strokes and a score on another scan; the old line is "Out-of-bag check". Grey-scale
  check between scans (`labels/<scan>.grey.json`; the 10 % limit is an assumption). Large
  feature sizes on a reduced copy (`FeatureSet.version`; 0.2.1 ignores that field).
- Prediction in 3D (`rvox-app/src/app/analysis/predict3d*`): section Prediction, class filter,
  export of the class map and one mask per class. The run over a whole scan is in
  `rvox-train/src/scan/`: its own tree shader (labels only, early stop), 3 tiles in flight per
  card, a second card of the same model, the picture fills front first, "Only inside the clip
  box", a stopped run is "Not complete" and cannot be exported. `rvox-forest-gpu` stays the
  reference; `rvox-train/tests/scan.rs` proves equal classes voxel for voxel.
  Measured on synthetic scans: 2016 x 2016 x 878 voxels in 231 s before, 10 s on two cards,
  21 s on one. The profile showed that the card, not the processor, was the limit.
- Counting: shape limits, surface rule, "Pick and find only what I can see", count without a
  project, drafts, export of the objects as a volume.
- Project and Compare: rename and delete groups, project lock with read-only, small-group
  warning, choice of picked or classifier counts.
- `rvox diagnostics --benchmark`.
- Class names and colours are stored in `labels/classes.json` of the project.
- Program icon: `tools/make_icon.py`.

**Tutorials.** Plan, 13 scripts and findings: `docs/manual/tours/08/` (`PLAN.md`,
`scripts/`, `FINDINGS.md`, `trial/`). Recording: `make.sh <NN>` writes a recording of 25 to
60 MB; keep those outside the repository for a video channel; `shrink.sh` writes the small
copy (3 to 15 MB) that the repository keeps. The example data are reduced copies of two real
scans with neutral names (`reduce_scan` example of `rvox-app`), kept outside the repository
and given by `RVOX_TUTORIAL_DATA`. The copies with `_spheres` have test spheres of a known
number added, because the real scans hold no countable small objects.

**Build rules on the owner's server.** The server stopped with a blue screen six times under
heavy disk load (a fault of the RAID controller). Since then, and without a further stop:
- one agent at a time, never two cargo commands at once, `CARGO_BUILD_JOBS=6`;
- `CARGO_TARGET_DIR` and all scratch files on the one disk that is not behind that controller;
- commit after every sound step. After an interrupted build, `cargo clean --profile dev`
  cures linker and compiler faults. A stop can zero a git ref or an index file: check
  `git fsck` and `git status` in each worktree after a restart.
- Run tests WITHOUT `RVOX_NO_UPDATE` (the updater tests need it unset); run the program in
  tests WITH it and with `--tour`.
- Each analysis tour says in its header which demo project it needs. Tours that need no
  project fail when `RVOX_ANALYSIS_PROJECT` is set.
- The draft workflow builds the draft again on every push while the version is unpublished:
  publish before pushing further changes.

**Open.**
- Not fixed from `FINDINGS.md`: F4 (the review queue hides a wrong object that has confidence
  1), F5 (colours of one slice need 1 s; the slice preview does not use the fast way), F10
  (double-click with Paint on), F11, F13; the stale-classifier warning is lost on restart.
- Never built: regions of a specimen, several particle types, an object classifier,
  ground-truth scoring, a full-resolution wand, seam control, readers for other scanner
  systems, code signing. A saved picked result keeps no voxels.
- Not tested: 16-bit scans in the analysis, DirectX 12 and a card of 8 GB or less for the
  whole-scan run, two different card models, integrated graphics, Windows 10 and 11, the
  update window by hand, file dialogs and real mouse use.
- Pictures of chapter 9 made before the newer controls; chapter 8 text still describes the
  old videos until the written tutorials are redone.

## 16. Crop regions and substacks (2026-12-28)

What exists: the section "Crop region" of the 3D view (box, cylinder, freeform outline; handles,
numbers, undo, a view of the inside only, "Save substack", "Save all"). The design is in
`DESIGN.md`, "How a part of the volume is cut out"; the manual text is in chapter 2.

| Part | Where |
|---|---|
| The region, point test, bounds, spans of a row | `rvox-core/src/crop.rs` (part of the contract: `Project::regions` holds it) |
| Cut and resampling | `rvox-proc/src/cut.rs` |
| Inside-only view | `rvox-render/src/crop.rs`, `CROP` in `shader.wgsl` |
| List, selection, undo | `rvox-app/src/croplist.rs` |
| Handles | `rvox-app/src/crophandles.rs` |
| Section, windows, drawing, files | `rvox-app/src/app/crop.rs`, `app/crop/paint.rs`, `app/crop/save.rs` |

- Tours: `docs/dev/tours/crop-region.tour` (needs `RVOX_CROP_EXPORT=<empty folder>`) and
  `crop-region-project.tour` (a new demo project for each run). Pictures of the manual:
  `docs/manual/tours/02/crop.sh`, without a dataset. New tour target `by:dx,dy`.
- Measured on a phantom of 1000 x 1000 x 1000 voxels, 8 bit: a turned region of the whole volume
  is resampled and written in 6.5 s with 8 threads; a drag of a handle takes the same time per
  frame with all voxels shown and with "Only inside".
- Not tested: real scans, a scan of slices above 1 billion voxels at full resolution, a real
  mouse, the folder dialog, "Show in folder", a graphics card with little memory.
- Not written: regions in the analysis project (they are in the project file of the viewer and in
  memory while the program runs), reading a region back from `crop-info.json`, the pick tools
  together with "Only inside", more than one outline for a region.

## 17. Tutorials, workshop, fixes (2026-12-28 and 2026-12-29)

- **Way of working from now on (owner):** larger work goes through a pull request and is merged
  after the owner approves it. Three were opened: the intro video with the scan name hidden,
  the 13 video tutorials with chapter 8 and the workshop walkthrough, and the fixes of this
  section.
- **Tutorials:** 13 videos (41:03). Tutorials 1 to 4 use two reduced example scans; 5 to 13
  use twelve full-resolution regions of one other scan, in the groups "Hairy part" and "Thin
  sheet". The first recording of 5 to 12 on the first scans was thrown away: the class for
  particles lay on parts of the specimen itself. The example data must hold real particles.
  The lists of "marked particles" were made by a tool, not by a person.
- **Recording again:** `docs/manual/tours/08/make.sh <NN>` with `RVOX_TUTORIAL_DATA` and
  `RVOX_TUTORIAL_WORK`; it keeps the project state after each tutorial, so one tutorial can
  be recorded alone. Change only captions in tutorial 6: its strokes decide the numbers of
  7 to 12. The full-quality recordings and the upload package for a video channel are kept
  outside the repository.
- **This section's fixes change the Count section** (one new row, "Count the class"). The
  videos of tutorials 9 to 12 were recorded again with the published 0.3.0 package; tutorial
  9 shows the list. **Run on all** took 13 s in the take that is kept; one earlier take on
  the same day took almost 4 minutes (cause not known).
- **Workshop:** `docs/workshop/` holds the walkthrough with neutral words. The owner keeps a
  package outside the repository with the full scan, twelve named substacks, the walkthrough
  in the words of the data, and reference results.
- **Server:** a plain copy of files between the two large volumes stopped the server too
  (2026-12-28). The event log shows bad-block errors on the system disk and resets of the
  disk controller since November. Keep heavy writes off those volumes; the packaging script
  builds in `target/dist` inside the repository, so point `target` at another disk first.
- **Not verified:** the reduced 3D colours on a real scan that fills the card; the warning
  lines for a missing class and for a reduced project scan on the screen; Crop region with a
  real mouse and the folder dialog.

## 18. Threshold engine (not in the program yet)

The engine of a threshold tool: automatic thresholds, a rule, a bit mask, clean-up and a count.
There is NO interface: no screen, no command, no help topic, no manual text, no entry in
`docs/changes.json`.

| Part | Where |
|---|---|
| Rule (manual limits or a method, keep above / below / between, clean-up), methods as an enum | `rvox-core/src/threshold.rs`: `ThresholdRule`, `ThresholdMethod`, `ThresholdSource`, `Keep`, `KeptRange` |
| Mask, 1 bit per voxel: sub-box, bytes of a box, reduced mask (any voxel of a block) | `rvox-core/src/mask.rs`: `BitMask` |
| Thresholds from a histogram, fraction kept without a mask | `rvox-proc/src/threshold.rs`: `auto_thresholds`, `fraction_in_range` |
| Rule on a volume or a box of it, plain threshold, grow | `rvox-proc/src/maskops.rs`: `apply_rule`, `threshold_mask`, `grow` |
| Remove small objects, fill holes | `rvox-objects/src/bitmask.rs`: `remove_small_objects`, `fill_holes` |
| Mask to object table | `rvox-count`: `count_from_mask` |

- A threshold `t` belongs to the class below it: "above" keeps values `> t`. Manual limits are
  both included in what is kept.
- Clean-up order: remove small objects (26 neighbours), fill holes (flood of the background with
  6 neighbours from the faces of the volume, in 3-D), grow. Grow is a dilation by a ball, not a
  cube, so that it reaches the same distance in every direction; at most 64 voxels.
- Memory: the mask (`voxels / 8` bytes). Grow adds `radius + 1` slices. Remove and fill add 4
  bytes per run of voxels along x, and stop with an error above 2^31 - 1 runs (fine noise on a
  very large scan). Removing small objects first does not lower that.
- On a box (`apply_rule` with a region) the clean-up sees the box only, so near its faces the
  result can differ from that of the whole scan. The thresholds still come from the whole scan.
- Not wired in: the rule is not stored in the analysis project or the project file; the run over
  a whole scan in `rvox-train/src/scan/` does not read a mask (it can be limited to a box only);
  there is no overlay of the mask in the views; `apply_rule` has a cancel but no progress.
- Time: `cargo run --release -p rvox-proc --example bench_threshold`.

## 19. The layout with three tabs (2026-12-29, version 0.4.0)

The owner decided the layout (a brief and a mock-up, kept outside the repository). Sections 11 to 17
use the names of before: read them with this table.

| Before | Now |
|---|---|
| Tab Slice view | Tab **Slices** (Slice view and Measure only) |
| Tabs Datasets, Compare | **Analysis** > All scans, step 6 Compare |
| Slice tab: Classifier, Features, Training | **Analysis** > step 2 Train (features, name, wipe line and more under Advanced) |
| Honest check, grey-scale check | step 3 Check |
| 3D tab: Prediction | step 2 Train, button "Show in 3D" |
| 3D tab: Pick, Count, Review | step 4 Count (Pick is the fold "By hand"), step 5 Review |
| Project tree at the left, sections Project and Classifiers | the project line; "Saved versions" in step 2 Train |
| Transfer function, Flight recorder | sections **Colours**, **Movie** |
| Load options section | a window: File > Load options, and a button in Dataset |

Rules that hold from now on:

- **No analysis controls on the tabs 3D view and Slices.** Their pictures still show the colours of
  the prediction and of the objects, so that movies and exports can show them.
- **One tool at a time.** A tool belongs to a place and to a section (`tools.rs`). It goes off on
  another tab, in another step, on the other picture of the step, and when the section of another
  tool opens; not when its own section folds. `Esc` stops it, `Space` moves the view. The tour
  `layout-tool-rules.tour` fails when a rule is broken.
- **Three or four main controls in a section, the rest under Advanced.** The open folds are kept in
  the settings (`open_folds`).
- **One warning colour** (`rvox_ui_help::WARN`), always with a sign and a text. The tests of
  `palette.rs` measure its distance (dE*ab of 1976, at least 20) from every colour of the interface
  in all four palettes, for normal vision and three kinds of colour-blindness. The smallest
  distance is 22.1. The simulation is that of Machado and others (2009).
- **New classes take the colours of the palette; stored ones are never changed.**

Not done, for later jobs: step 1 Mask has a line of text only (the engine is in section 18); no
"Only inside the mask", no "Use the neighbours", no "Propose classes". The number of trees has no
control. The section Measure has no fold.

Out of date until they are made again: chapter 8 with all tutorial videos and its tour scripts,
the walkthrough in `docs/workshop/`, the intro video, the pictures of `docs/img/` and of the
website that show the side panel. The pictures of the example dataset in chapters 1 to 7 are from
before. Most of them show the data only; some show old names or the old tab bar: `01/status-loading`,
`05/colours`, `06/ortho-measure`, `06/bylabel`, `06/coords`. The tours `docs/manual/tours/01` to `07` have the new names, but
they were not run (they need the example dataset); `docs/manual/tours/layout.sh` makes the pictures of
the window and of the panels without it.

Not verified: a real mouse and a real space bar (key repeat of Windows), the file dialogs, a real
colour-blind user, the settings of a real user after the update.

## 20. Step 1, Mask (2026-12-29, version 0.4.0)

The step that section 19 left empty. Manual: chapter 9, "Step 1, Mask".

| Part | Where |
|---|---|
| Panel (no files, no engine types) | `rvox-ui-analysis/src/mask.rs` |
| State, preview, background work, mask in force, rule of the project | `rvox-app/src/app/analysis/mask.rs` |
| Pictures of a slice, `build_mask` (clean-up that falls back to the plain threshold) | `rvox-proc/src/maskops.rs` |
| Rule of a project (`MaskRule`, "Method again" or "Same numbers"), words of a rule | `rvox-core/src/threshold.rs`; field `mask` of `AnalysisProject` and of `ResultRef` |
| Prediction inside a mask | `rvox-train/src/scan/` (`classify_scan_inside`, `classify_volume_inside`), `Session::set_inside` |
| Results from a mask, status with a mask | `rvox-project/src/results.rs` (`begin_mask_result`, `with_mask`), `rvox-count` (`Method::Mask`, `save_result_in_mask`) |

How it works:

- **Preview.** A slice is compared with the limits on the processor, for the slices on the screen only.
  While a limit is dragged, a large slice takes fewer pixels. The mask of the whole scan is made in a
  thread when something needs it: the clean-up, the 3D view, "Use as mask", "Count these objects".
- **Prediction.** Tiles without a voxel of the mask are left out. The labels of the others come back to
  the processor, which cuts them, also for the 3D picture. `tests/scan_mask.rs` proves: inside, the
  classes of the run without a mask; outside, label 0.
- **"Only inside the mask"** acts on training, on the slice colours and on the prediction in 3D. A count
  from the classifier always goes inside the mask when there is one.
- **Results.** The rule of the mask is kept apart from the counting rules, so the results of older
  versions stay current. `Analysis::status_text` is the text that results are compared with; it holds
  the mask in force. Another mask makes a classifier result "older" (`StaleReason::MaskChanged`).
  Picked results do not depend on the mask.
- **A count from the mask** writes the voxels of the mask into a label file with the value 1, so the
  views, the export of the objects and drafts work as for a classifier count.
- **3D.** The overlay of the renderer has a third owner, the mask, while the step shows the 3D view.

Tests: `rvox-train/tests/scan_mask.rs`, `rvox-app/tests/old_project.rs` (a project of 0.3.0 opens
unchanged), and unit tests in each file. Tours: `analysis-mask`, `analysis-mask-train`,
`analysis-mask-count`. Speed: `cargo run --release -p rvox-train --example scan_speed -- 1600 1600 1600
ways=file2 mask=ball` and `cargo run --release -p rvox-proc --example bench_threshold 1600`.

Measured on a synthetic scan of 1600 x 1600 x 1600 voxels, 8 bit (two cards, 40 threads):

| What | Time |
|---|---|
| Preview of one slice, all pixels; every second pixel (drag) | 10 to 17 ms; 4 to 5 ms |
| "Use as mask", plain threshold | 0.4 s |
| "Use as mask" with Fill holes, a mask with noise | 9 s |
| Remove specks or Fill holes in pure noise (the worst case) | 39 s each |
| The mask to the 3D view (4 GB) | 8.6 s, at most 31 ms in one frame |
| Prediction to a file, no mask; a ball of 20 % | 10.1 s; 4.1 s |
| The same with 20 % of the voxels at random | 33 s: no tile is left out, and the label file is much larger |

Limits: a stored row of painted voxels (`labels/<scan>.samples.json`) follows the mask that was in
force when it was written. RVox 0.3.0 ignores the mask of a project, and when it saves such a project
the rule is lost. "Same numbers" of an automatic method shows as Manual on the other scans.
Not tested: a real scan, a real mouse, a scan of the largest size in the window.

## 21. Run log (2026-12-29, version 0.4.0)

One log file for each run of the program, with the steps of the user, the jobs and crashes.
Manual: chapter 7, "Run log".

| Part | Where |
|---|---|
| Files, lock of a running run, retention, old `rvox.log`, "did not end normally" | `rvox-session/src/runlog.rs` |
| Logger, line format, `Job`, panic hook, header and end line | `rvox-session/src/logging.rs` |
| Local time, memory, Windows version, stack addresses, Windows exception filter | `rvox-session/src/os.rs` |
| Folders and user name replaced by placeholders | `rvox-session/src/redact.rs` |
| Uses of controls (clicks, values) | `rvox-ui-help/src/watch.rs`, called by `tip` |
| Steps once per frame, crash message, "Save a report" window | `rvox-app/src/app/run_log.rs` |
| The zip of a report | `rvox-app/src/report.rs` |

Rules:

- **A new control needs no log code**: `tip` notes it. A new background job starts a `Job`; a new window goes into
  `windows()` of `run_log.rs`; an action on a picture (not a widget) writes its own line with `log::info!(target: STEP, ...)`.
- A step, job, warning or error line is written and a thread calls `sync_data` at once; errors of a panic are synced
  before the program goes on. Cost on the build disk: median 14 microseconds per line (`cargo run --release -p
  rvox-session --example log_cost -- <folder>`); waiting for `sync_data` costs about 1.2 ms, so the window does not wait.
- **Tests and tours never use the log folder of the user.** A tour writes to `<tour-out>/.tour-logs`; `RVOX_LOG_DIR`
  overrides the folder for every run. `RVOX_TOUR_CRASH_MESSAGE=1` lets a tour show the crash message;
  `RVOX_REPORT_DIR` saves a report without the file dialog. Tour command `crash` panics on purpose
  (`run-log.tour`, then `run-log-message.tour`).
- To get the old and new values of sliders and fields, egui's accessibility tree is switched on
  (`record_uses`); nothing reads it outside the program.
- Release download: `tools/package_release.py` ships `rvox.pdb` with the public symbols (`/PDBSTRIPPED`, about
  3 to 4 MB more in the zip), with folder names overwritten. Without it the call stack has only `rvox.exe+0x...` offsets.

Not covered: camera moves, slice steps with the wheel, clicks on painted table rows, drags on pictures except
paint strokes, picks, measurements, crop regions and the clip box. A stack overflow on a thread other than the
window thread may leave no line. Not tested: a real power loss, a real GPU loss, a real file dialog.

Checks on 2026-12-29 (Windows): `cargo test --workspace --no-fail-fast` 1326 passed, 0 failed, 15 ignored; clippy 0; manual and site
checks 0 problems; 27 developer tours passed (not run: the 3 lock tours, `demo-scan`, `intro`). `crop-region-project` writes an
error line about the size of the 3D colours ("64x64x64 voxels but the volume is 32x32x32"), which the branch before this one
wrote too.

## 22. Use the neighbours: Smooth the result (2026-12-29, version 0.4.0)

"Use the neighbours" of the layout brief, first half. **Second pass** and **Both** are grey in the
list; `NeighbourUse` (`rvox-core/src/analysis.rs`) holds all four, and `AVAILABLE` in
`rvox-ui-analysis/src/training.rs` says how many can be chosen. Manual: chapter 9, "Smooth the
result".

| Part | Where |
|---|---|
| Setting (`Neighbours`, radius 1 to 3), field `neighbours` of `PixelClassifier` | `rvox-core/src/analysis.rs` |
| Votes, the sums on the processor, the definition in words | `rvox-train/src/smooth.rs` |
| Votes on the card (`VOTES`), sums on the card for a run | `rvox-train/src/scan/forest.wgsl`, `scan/smooth.wgsl`, `scan/smooth.rs` |
| Slice preview | `Predictor::classify_inside`: votes of the box around the slice from the card, sums on the processor |
| Scores | `Session::check_strokes`, `score_scan` (loads the other scan through `ScanCheck::load`) |
| Test | `rvox-train/tests/scan_smooth.rs`: CPU reference against the tiled run and the preview |

- **Votes, not labels.** A vote is the share of the asked trees, one byte. The early stop of the
  fast shader stays: without it the run over 1024^3 voxels took 4.6 s for 2.7 s (+70 %); with it
  3.15 s (+17 %). So the share is over the trees that were asked, not over all trees.
- The sums are whole numbers, so the card and the processor agree voxel for voxel.
- The features are computed on the tile grown by the radius (x and y only with 2-D), which is
  what makes the halo grow. `even_value` looks that much further too.
- The setting is part of the classifier file (not written when Off, so old files and hashes stay).
  A change of it on a saved classifier counts as "not saved" (`classifier_for_count`,
  `saved_version_of`): **Save as vN** keeps it.
- `ResultSummary::smoothing` records it for each count, also in drafts and in
  `prediction-info.json`.

Measured on a synthetic scan of 1024^3 voxels, 8 bit, 4 feature channels, radius 1
(`scan_speed 1024 1024 1024 version=1 smooth=1 ways=file,file2,both2`):

| Way | Off | Smooth |
|---|---|---|
| One card, to a file | 5.4 s | 6.7 s (+22 %) |
| Two cards, to a file | 2.7 s | 3.15 s (+17 %) |
| Two cards, picture and file | 2.75 s | 3.25 s (+18 %) |

A slice preview computes the slices above and below and sums on the processor (`scan_speed ...
preview`): a slice of 1024 x 1024 takes 0.32 s for 0.24 s, with radius 3 0.66 s; a slice of
2000 x 2000 takes 1.3 to 1.6 s for 0.83 s.

Also in this change:

- The step Mask said "above 106" where its field says "from 107". `ThresholdRule::range_words`
  now says "from", "to" and "from ... to".
- The error line of `crop-region-project` ("64x64x64 voxels but the volume is 32x32x32") was a
  defect: the objects of a scan that was just opened were sent to the card while it still held
  the volume of before, and they then stayed hidden. The overlays now wait for the volume
  (`VolumeRenderer::volume_dims`).
- A tour fails when the program logged an error (`rvox_session::error_lines`). A cancelled job is
  logged as "cancelled", not as an error.
- The logger test of `rvox-session` failed now and then when a line of another test came between
  its repeated lines; it now tries again.
- Checks on 2026-12-29: `cargo test --workspace --no-fail-fast` 1332 passed, 0 failed, 15
  ignored; clippy 0; manual and site checks 0 problems; 28 developer tours passed (`run-log` ends
  in a crash on purpose). Not run: the 3 lock tours, `demo-scan`, `intro`.
- `rvox compose` and `rvox annotate` write a run log like any run: set `RVOX_LOG_DIR` for the
  picture scripts when the log folder of the user must stay as it is.

Not tested: a real scan, 16-bit data in the window, the radius slider with a real mouse, a second
card of another model. Smoothing on the processor was tested on a small volume only.


## 23. Use the neighbours: Second pass (2026-12-30, version 0.4.0)

The second half of "Use the neighbours" ("auto-context"): a second forest that sees the image
features AND the votes of the first forest around each voxel. All four entries of the list work.
Manual: chapter 9, "Second pass". Formulas: `analysis-math.md`, "Second pass".

| Part | Where |
|---|---|
| `SecondPass` in `PixelClassifier::second`, `neighbours_words`, `same_answers`, `at_voxel_size` for both passes | `rvox-core/src/analysis.rs` |
| File of a classifier (`classifier_json`, `classifier_from_json`), used by the project and by `rvox-forest` | `rvox-core/src/analysis.rs` |
| Context on the processor (the definition in words) | `rvox-train/src/context.rs` |
| Context on the card: vote images in a buffer to features | `rvox-features-gpu/src/votes.rs`, `votes.wgsl` |
| The second forest on the card | `rvox-train/src/scan/forest.wgsl` with `context.wgsl`; `CardForest::classify` |
| Honest training | `rvox-train/src/second.rs` |
| Session: `train_second`, `second_missing`, `predict_first`, `OtherScan` | `rvox-train/src/session.rs` |
| When it trains, which pass is on screen | `rvox-app/src/app/analysis/train.rs` (`second_due`, `note`, `not_ready`) |

How it works:

- **Votes.** The first 32 trees of the first forest vote (one byte per class). All 100 trees gave
  the same accuracy in the tests and made a run 3.2 times as long as one pass; with 32, and 64 trees
  in the second forest, it is 1.8 times. There is one vote image per class, with two classes only
  one. (A layer "next to the background" is one cut with the image of the background, and a mixture of
  all others without it, so none is left out with three classes or more.)
- **Context.** For each image the vote itself and Smoothed at 2, 4 and 8 voxels (of the scan that was
  open during the training; micrometres for other scans). Edge strength of the votes was not added:
  the tests had no room left for it. The values are rounded to 1/1024: without that, a cut of the forest
  could fall between the sums of the card and of the processor in an even area.
- **Honest training.** Three parts of whole strokes; the votes around a part come from a forest that did
  not see it. The figure in the panel comes from held-out strokes too, not from the out-of-bag
  trees: with classes drawn at random for whole patches, out-of-bag gave 84 %, the held-out figure 52 %.
- **Other scans.** The second pass needs the voxels around the painted ones, so the other scans of
  the project are loaded (`OtherScan`). Scans that come from the cache file stay open; others are loaded for
  each training. A scan that cannot be loaded trains the first pass only, and a line names it.
- **The classifier says what it does.** `Session::neighbours` is the wish of the user,
  `classifier().neighbours` what the classifier can do. With a wish for a second pass that is not
  trained, `not_ready()` stops counts, the 3D prediction and saving.
- **Tiles.** Up to 256 voxels on a side (in steps of 32 down to what fits 3 GiB and the buffers of the
  device), 2 in flight. A tile that the card refuses is made in parts (`parts_of`), then on the processor.
- **Stored format.** `{"forest": "This classifier has a second pass. It needs RVox 0.4.0 or newer",
  "two_pass": {...}}`. Tried with the code of the tag v0.3.0: it stops with that sentence. The project
  store wrote classifiers on its own before; both writers now use the two functions of `rvox-core`.

Accuracy (`rvox-train/tests/second_context.rs`, `--nocapture` prints the table): hollow objects with the
same shell around a bright or a dark core, features of a new session, voxels of a part without strokes.

| | Off | Smooth | Second pass | Both |
|---|---|---|---|---|
| The two shells, right | 50.0 % | 39.9 % | 99.9 % | 99.7 % |
| All voxels, right | 93.6 % | 92.5 % | 99.8 % | 99.6 % |
| The two shells, image features up to 8 voxels ticked | 99.6 % | 99.3 % | 99.9 % | 99.6 % |
| Three materials of three grey values, much noise, all voxels | 99.8 % | 99.8 % | 99.9 % | 99.9 % |

So it does not help where the grey value decides, and a user who knows the distance can also tick larger
features.

Measured on a synthetic scan of 1024^3 voxels, 8 bit (`scan_speed 1024 1024 1024 second [smooth=1]`):

| Way | Off | Smooth | Second pass | Both |
|---|---|---|---|---|
| One card, to a file | 5.1 s | 6.5 s | 9.4 s (1.8 times) | 10.6 s (2.1 times) |
| Two cards, to a file | 2.6 s | 3.2 s | 4.7 s (1.8 times) | 5.1 s (2.0 times) |
| Two cards, picture and file | 2.75 s | 3.2 s | 4.7 s (1.7 times) | 5.2 s (1.9 times) |
| Two cards, 21 feature channels | 5.15 s | | 9.9 s (1.9 times) | |
| Training, 20 000 painted voxels | 0.1 to 0.3 s | | 1.0 to 1.5 s more | |
| Slice of 2000 x 2000 | 0.8 s | 1.3 to 1.6 s | 1.9 s | 2.3 s |
| Slice of 1024 x 1024 | 0.24 s | 0.32 s | 0.47 s | 0.58 s |
| Memory of the card for the run | 0.2 GB | | 4.3 GB; 9.7 GB with 21 channels | 5.7 GB |

The memory does not depend on the size of the scan: a scan of 3712 x 3712 x 2511 voxels has 15 x 15 x 10
tiles of the same size.

Also in this change:

- "Show in 3D" on a scan that was not in the 3D view yet said "an overlay needs a volume". It now waits
  until the scan is on the graphics card.
- A score on another scan with another voxel size used the scales of the open scan in voxels. It now
  keeps them in micrometres, as a prediction does.
- `make_shells_scan` (example of `rvox-app`) writes the scans of the tour `analysis-second-pass.tour`.
- Checks on 2026-12-30 (Windows): `cargo test --workspace --no-fail-fast` 1351 passed, 0 failed, 15
  ignored; clippy 0; manual and site checks 0 problems; 29 developer tours passed (`run-log` ends in a
  crash on purpose). Not run: the 3 lock tours, `demo-scan`, `intro`.

Not tested: a real scan; a scan of the largest size; a card with little memory (its path is tested with a
switch that acts like one); a second card of another model; 16-bit data in the window; a second pass over
several scans in the window (the session tests cover it); a real mouse during Live update. In the tests the
two passes were not worse than one, but a second pass can learn surroundings that another scan does
not have; no test shows how much that costs.


## 24. Propose classes, and tours that end (2026-12-30, version 0.4.0)

"Propose classes" of the layout brief: RVox finds groups of voxels that look alike, without painting; the user
names, merges and takes them as classes with a few labels, corrects with the brush, and trains. Manual:
chapter 9, "Propose classes". Formulas: `analysis-math.md`, "Proposed classes".

| Part | Where |
|---|---|
| e-means, Lloyd to compare with, random generator | crate `rvox-cluster` |
| Sample, standardise, cluster, choose labels | `rvox-train/src/propose.rs` (`propose`, `seed_voxels`) |
| `Proposal` (the stored file), merge, the rule "nearest centre" | `rvox-train/src/groups.rs` |
| The rule on the card, for slices and whole scans | `rvox-train/src/scan/centres.wgsl`, `ScanForest::of_centres`, `Predictor::of_groups` |
| Window (no files, no threads) | `rvox-ui-analysis/src/propose.rs` |
| State, threads, colours, groups to classes, storage | `rvox-app/src/app/analysis/train/propose.rs` |
| 3-D view | `predict3d.rs`: `Source::Groups`; `predict3d/job.rs`: `Rule::Groups` |

How it works:

- **The algorithm** is e-means (arXiv:2611.09501, code in faiss `contrib/e_means`, MIT; notice in
  `THIRD-PARTY-LICENSES`, which the package script adds to the licences of the download). It is a new
  implementation of the plain form with revival by cost and the closing pass. The constants are those of the
  `main` branch of faiss on 2026-12-30 (README). The released package 1.16.1 has older constants for the batch and the
  step, and the tables of the paper have others again.
- **Proof.** `rvox-cluster/tests/reference.rs` holds results of the original Python code on five data sets (its
  random numbers were replaced by our generator, nothing else): the same revivals and relabelled rows, centres equal
  to 5e-6. `tests/against_lloyd.rs`: the median loss is that of Lloyd with k-means++ to 3 %.
- **Sample.** 262 144 voxels from 2048 blocks of 16 x 16 x 16 at random places of the scan or the mask; fixed seed.
- **Weights.** Each channel is divided by its standard deviation; then all features but "Smoothed" count a quarter.
  With equal weights the few border voxels took a group and two materials fell together: 50 to 94 % of the voxels
  right on six synthetic scenes, 89 to 99.7 % with a quarter.
- **Eight starts**, the best stays: with 4 groups a single start ended at 3 times the loss in 1 of 10 runs.
- **Labels.** At most 100 spots of at most 13 voxels for each group, 30 of them in the shown slice, from the clearer
  half of its voxels. One Undo step.
- **Classes.** The groups take the place of the three first classes only when nothing was painted, renamed or trained,
  in this scan or in another one of the project: label numbers of other scans must keep their class. Else they are added.
- **Storage.** `labels/<scan>.proposal.json`. Nothing in `project.json`, so older projects and versions are not touched.
- The colours are not stored: they are those that the classes of the groups will get, from the palette in force.
- The groups cannot be exported or counted: a group is not a class until the user checks it.

Measured on a synthetic scan of 1024^3 voxels, 8 bit (`propose_speed 1024 1024 1024 [heavy]`), 4 groups:

| | One card | Two cards |
|---|---|---|
| Proposal, 4 feature values | 2.5 s | 1.5 s |
| First coloured slice, from the click | 2.6 s | 1.6 s |
| Groups of the whole scan, to a file | 2.9 s | 1.9 s |
| Proposal, 21 feature values | 7.5 s | 4.4 s |
| Groups of the whole scan, 21 feature values | 6.8 s | 4.4 s |

In the window, with the phantom of 1024^3 voxels: 1.8 s from the click to the table with two cards, 2.7 s with one;
"Show in 3D" 1.5 to 1.6 s with either.

e-means alone, 262 144 rows of 4 values, one thread: 0.09 to 0.15 s for 2 to 8 groups; eight starts on eight threads
0.15 s. The original Python code took 0.42 s for 4 groups on rows of the same kind. Lloyd with k-means++ (our code, one thread) took 0.02 s for 2
groups, 0.12 s for 4 and 1.06 s for 8: e-means is slower for 2 or 3 groups, equal for 4 and 7 times as fast for 8.
The features take most of the time, so this choice does not decide the speed of the button.

**Waiting for the card in the window.** With vertical sync (`Fifo`, the eframe default) a frame's submission waits
on the card for a free picture of the window, and wgpu chains every later submission to it. So a wait for any work
lasts until the next pictures are on the screen: about 30 ms for a blocking wait and 90 ms in the polling loop of
`scan/card.rs` on the build server (Remote Desktop), 0.2 ms with `Mailbox` or `Immediate` in a trial. Rule: **submit all
tiles, then wait once** (`Predictor`: `batches`, at most 256 MiB on the card for a run of tiles; `GpuForest::read_many`;
`CardForest::labels` and `votes`). `examples/slice_speed` shows the cost without a window, by keeping other work on the
card. In the window, a slice of 1238 x 1238 voxels: one pass 3.3 to 0.35 s, smoothed 9.2 to 0.6 s.

Still one wait for each tile: the features of the strokes for a second pass (`card.context`, "train the second pass"
3.0 s, 0.8 s with `Mailbox`), and each exported frame (`renderer.rs`, not measured). A present mode that does not
block would help every such place; it was not changed, because it needs a check of what the adapter offers and then
draws as often as it is asked.

**Tours that end.**

- A tour that failed in `wait target` left the program running: it asked for one more frame to close the window, and
  that frame did not come. This was not a matter of the Remote Desktop session: it happened in both of two tries, on a
  window in plain sight. The run of 8.5 hours failed in exactly that way (its log has the error at 00:49 and the end at 09:23,
  when the reconnected session drew the window). The window is now closed in the frame of the failure.
- `app/tour/watchdog.rs` ends the process when that does not work, and `--tour-timeout` limits every tour.
  `tour-scripting.md`, "The end of a tour", says what is known of minimised and disconnected windows.
- Tours put the pointer on the tab bar (`win:0.5,0.044`), not on the load statistics of the status bar, whose
  tooltip could get into a picture.


## 25. System check and load limits (2026-12-30, version 0.4.0)

"System check and load limits" of the layout brief: at the first start RVox looks at the computer and offers settings;
Load options has soft and hard limits from the system. Manual: chapter 1, "The first start" and "Load options"; chapter 7,
"System check" with the rules.

| Part | Where |
|---|---|
| What the computer has (`System`), one line for each part, fingerprint | `rvox-system/src/lib.rs`, `os.rs` |
| The rules: ONE table in words (`RULES`), in code (`recommend`), "What decides speed" (`factors`) | `rvox-system/src/rules.rs` |
| Needs of a scan, soft and hard limits | `rvox-system/src/limits.rs` |
| Another computer for tests and tours (`RVOX_FAKE_SYSTEM`) | `rvox-system/src/fake.rs` |
| Memory of a card (Vulkan budget, DXGI) | `rvox-render/src/facts.rs`, example `card_memory` |
| Measurements, settings to choices and back | `rvox-app/src/system.rs` |
| Window, line "The hardware changed" | `rvox-app/src/app/system_check.rs` |
| Pictures of the window without waiting, rate held by the program | `rvox-app/src/app/pacing.rs` |
| Load options | `rvox-ui-panels/src/load_options.rs` |

Rules that hold from now on:

- **A rule stands in three places**: `RULES`, `recommend` and the manual. A test compares the first and the last.
- **Nothing is applied without a click.** The one exception: a new installation (no settings file) starts with the load
  options of the computer, because there are no values of a user yet. The commands `render`, `turntable` and `info` do the same.
- **Saved values are never changed by a limit.** `Limits::hold` cuts them for the load only.
- **Tours know nothing of the computer** unless `RVOX_SYSTEM_CHECK` is set, so their pictures are the same everywhere.
  `RVOX_SETTINGS_DIR` and `RVOX_CACHE_DIR` keep a normal start away from the settings and the cache of the user.
- A new setting that has no other place in the program gets its control in `edit` of `system_check.rs`.

Limits, and how they were checked (card with 44.5 GB, driver 572.61, second card of the server):

| Texture | Interface | Result |
|---|---|---|
| 3712 x 3712 x 2511, 8 bit, 32.2 GB | Vulkan | made, written and read back; takes 32.24 GB |
| 3500 x 3500 x 3600, 41.1 GB | Vulkan | taken |
| 3600 x 3600 x 3700, 44.7 GB | Vulkan | refused |
| 2048 x 2048 x 1000, 3.91 GB | DirectX 12 | taken |
| 2048 x 2048 x 1020, 3.98 GB; 2048 x 2048 x 2048, 8 GB | DirectX 12 | **refused: out of memory** |

- The hard limit of the card is its memory less 5 percent and 0.5 GB (41.7 GB here). The number that we compute for a texture was
  never below the measured one, and at most 2 percent above it.
- **DirectX 12 takes no volume of 4 GB or more in one piece**, whatever the card has. Before, the fixed budget of 4 GB hid this.
- The driver of NVIDIA names 4 GB as its largest piece and gives much more. For cards of other makers this was not tried: the
  recommended budget stays at the piece that the driver names, and more gives a line.
- The loader no longer ends the program when main memory is not enough (`try_zeroed_vec`), and a load that cannot fit is stopped.

In the window, a scan of 3712 x 3712 x 2511 voxels (`make_large_scan`): 1/3 with the values of before; full resolution with the
recommended ones, 40 s to load and 21 s to send to the card, no cache.

**Not waiting for the screen.** `Mailbox`, else `Immediate`, and only when the surface offers it; eframe can change it while the
program runs. The program sleeps before a picture, to the rate of the screen. The wait does not come back: 83 ms with `Fifo`,
1.4 to 1.6 ms with `Mailbox` at 32 pictures per second (the rate of this Remote Desktop session). With DirectX 12 there is no
such wait here (1.6 ms and 1.0 ms), so the rule asks for a gain of two times. `analysis-second-pass.tour`:
"train the second pass" 1.35 s to 0.33 s, a slice of 240 x 240 0.15 s to 0.06 s, "check the classifier" 4.6 s to 1.8 s. On
battery, and after an error of the card, the window waits again.

The check takes 3.1 s here, 1 s of it for the test of the window. The time of a picture grows with the SQUARE of the side
(0.68, 2.0 and 10.4 ms for 256, 512 and 1024 voxels), not with the side.

Reasoned, not measured: every rule for a card of less than 45 GB, another maker, integrated or software graphics, fewer than
40 threads, a rotating, network or full drive, and battery. The laptop in the tour has faked numbers on this card. Not tested: a
real laptop, a screen of 60 Hz or more at the computer itself, a card that offers no `Mailbox`, a graphics error during the
test of the window, a real change of hardware, the folder dialog of the cache.

Also in this change:

- **Unit tests wrote the settings file of the person who ran them.** A test of `state.rs` finishes a load, which saves the
  settings, and its state had no folder of its own. `cargo test` therefore replaced `settings.json` by the default values. A
  test now writes nothing there (`AppState::save_settings`; the test `tests_do_not_write_the_settings_of_the_user`).
- Checks on 2026-12-30 (Windows): `cargo test --workspace --no-fail-fast` 1410 passed, 0 failed, 16 ignored; clippy 0; manual and site checks 0
  problems. Tours run: the three of this section, `layout-palettes`, `layout-tool-rules`, `crop-full`, `analysis-train`,
  `analysis-second-pass`, `analysis-predict3d`, `demo-phantom`, `run-log` (ends in a crash on purpose), `run-log-message`.


## 26. The check says what the neighbours changed (2026-12-30, version 0.4.0)

The trap that it catches, seen on a real scan: with a few strokes, and Background painted in the open air only, a second
pass made one block of a region of thin hairs. The honest check gave the same number as without it, because no painted voxel lay
between the hairs. Manual: chapter 9, "Changed by the neighbours". Formulas: `analysis-math.md`, the same name.

| Part | Where |
|---|---|
| Counts for each pair of classes and each slice, the rule and its limits | `rvox-train/src/changes.rs` (`Changes`, `not_checked`) |
| Sample of the scan, classes that were painted apart from all others | `rvox-train/src/coverage.rs` |
| The count on the card; the classes of the first pass for a slice | `rvox-train/src/scan/changes.wgsl`, `scan/changes.rs` |
| Panel (no files, no threads) | `rvox-ui-analysis/src/changed.rs` |
| Count of the whole scan, warning, tint, "Paint here" | `rvox-app/src/app/analysis/train/changed.rs` |
| Share in stored results | `ResultSummary::changed`, `changed_most`; column "Changed", Compare |
| Third layer of a slice picture | `SlicePaint::marks` (`rvox-ui-slice`) |
| Tint | `palette::changed_color`; a test holds its distance from the classes and from the warning colour |

How it works:

- **Nothing is classified twice for it.** A slice brings the classes of the first pass with it (`Prediction::first`,
  `Prediction::changes`). A run over a scan compares the votes with the labels in the submission that makes them
  (`ScanRun::changes`); so each count and "Run on all" has the numbers without asking. "Count the whole scan" is such a run
  whose labels do not leave the card.
- **The first pass of a second pass is that of the 32 trees that vote**, not that of all 100. In the test 0.3 to 0.4 % of the
  voxels differ from "Off". For "Smooth the result" it is "Off" exactly.
- **What the check covers** is counted on the voxels that the check classified itself (`Score::changes`), with the classifiers
  that did not see them. So the number and its coverage belong together.
- **The rule**: the table with the cases and the limits stands at `LARGE_SHARE` in `changes.rs`; `tests/changes.rs` runs the
  cases and prints them.
- **The tour `analysis-second-pass` shows a warning, and it is right**: the two shells changed places correctly, but the second pass
  also made the shells a voxel thicker (all 643 such voxels of the test are wrong), and nobody painted at that border.
- The check looks at 64 boxes of 64 voxels on a side more, and at 48 places for a class that seems to be painted apart.
- The texts say "Background to Hair": the fonts of the window have neither U+2192 nor U+27A1; both show as a box.

Measured on a synthetic scan of 1024^3 voxels, 8 bit, with and without the count (`scan_speed ... uncounted`), three runs each:

| | without | with | "Count the whole scan" |
|---|---|---|---|
| Second pass, one card | 9.0 to 9.5 s | 8.9 to 9.5 s | 9.3 to 9.7 s |
| Second pass, two cards | 4.4 to 4.8 s | 4.5 to 4.9 s | 4.5 to 4.7 s |
| Smooth the result, one card | 7.0 to 7.5 s | 7.1 to 7.5 s | 7.7 to 7.9 s |
| Smooth the result, two cards | 3.5 to 3.7 s | 3.4 to 3.5 s | 3.4 to 3.5 s |
| Both, one card | 10.7 to 11.8 s | 11.8 to 12.4 s | 10.6 to 11.5 s |
| Both, two cards | 5.0 to 5.2 s | 5.3 to 5.5 s | 5.0 to 5.3 s |

With one of the two settings the count costs less than the runs differ among themselves; with Both about 6 % more. (Other
programs used the cards at the same time, so take these as rough.) Few voxels changed in that
scan (0.04 %); a scan where many change adds more numbers on the card and was not measured. A slice of 1024 x 1024 with a second
pass takes 0.31 to 0.36 s, with the classes of the first pass.

Limits: the program does not know which class is right, so a wrong change that is painted right by chance, or one below the limits,
gives no warning. "Next slice with many changes" counts all changes, also when one is chosen. In the ortho layout the part is about the
plane that was chosen last. A score on another scan has the sample of that scan in its line; the warning is about the open one.
Not tested: the scan where the trap was seen, 16-bit data in the window, a real mouse, a card with little memory.

Checks on 2026-12-30 (Windows): `cargo test --workspace --no-fail-fast` 1426 passed, 0 failed, 16 ignored; clippy 0; manual and site
checks 0 problems. Tours run: `analysis-check-changed`, `analysis-second-pass`, `analysis-smooth`, `analysis-checks`, `analysis-train`.

## 27. The 18 video tutorials of 0.4.0 (2026-12-30, final takes 2027-01-02)

The course, the data and the order are in `docs/manual/tours/08/PLAN.md`; how to record again in `RECORDING.md`; what was learned
in `FINDINGS.md`. The written chapter is `docs/manual/08-tutorials.md`.

| Part | Where |
|---|---|
| Tours, one for each video | `docs/manual/tours/08/NN-*.tour`; `make.sh NN` records, `shrink.sh` makes the small copy |
| The classifier of Tutorial 12 | `docs/manual/tours/08/prepare/12-few-strokes.tour` |
| Time that a voice needs | `docs/manual/tours/narration.py`, measured speech in `08/speech.json` |
| Check | `docs/manual/tours/check_tutorials.py`: 18 videos, 5 minutes, 25 MB, the voice time, signs that a voice cannot say |
| Pictures of the chapter | `docs/manual/tours/08/make_pictures.py` (times of the last takes) |

- **Programs.** The videos show the released RVox 0.4.0. Tutorials 7 to 17 were recorded with a build of commit `9f971a2`, which
  has the same code under `crates/` as the release. Tutorial 18 was recorded with the released `rvox.exe`, because it shows
  **What's new**. Tutorials 1 to 6 need `RVOX_OPEN_FOLDER` and `RVOX_MOVIE_EXPORT` (`app.rs`, in no release yet).
- **The development after 0.4.0 is not in the course.** `RECORDING.md`, "When the next version is released", lists what to do.
- **Room for a voice-over.** Every caption stays until the voice has read it, and 0.3 s more. The words-per-minute rule was too
  short for captions with numbers, so the check uses the measured speech of each text (Kokoro-82M, af_heart, speed 0.9). No video
  has sound.
- **A score is not a picture.** The first takes had a good score beside a wrong picture in five tutorials (9, 11, 12, 13 and,
  with the count, 14). The cause was the same: no Background was painted beside the hairs. Where a mistake stays, a caption names it.
- **A caption is not a picture either.** In the final check, four takes said something that the frame did not show: the small
  particle of Tutorial 14 had no voxel of its class, the review of Tutorial 15 spoke about objects outside the zoomed view, its
  pointer for the missed object was on a counted one, and a caption of Tutorial 10 named two particles on a slice with one. Look
  at the frame at the time of each click, not only at the end of each caption.
- **The clump rule is off at the end of 8, 14 and 16, and in 15 and 17.** The particles differ in size, and with the rule a large
  one counts as several. While the rule is on, a caption names the objects and the estimate apart.
- **The warning of section 26 on the real scan:** with few strokes the second pass changed 14 % of slice 60 (Background to Hair
  13 %, about 8.5 % of the scan), 1 of 1496 checked voxels changed in the same way, the score stayed at 97 %, and the warning
  showed. After three Background strokes the closed step still read 1.7 % changed, not checked, and hairs near the wall still
  touched. After five more, 0.7 % of the slice changed, no warning showed, the score was 97 % and most hairs were separate. The
  line about a class that was painted only far from the others did not show.
- **Numbers of the analysis course** (they change when a stroke changes): Tutorial 11: 98 % held out, 99 % on the second region.
  14: 74, 70 and 69 with the clump rule, 48 objects without it, 38 of 42 marked particles (33 with version 1). 15: 49 after the
  review, 41 of 42. 16: 53 with the rule, 32 objects without, 29 of 36. 17: medians 119 and 9.5, p 0.00433; three groups p 0.00173.
- **Traps of the tour engine:** a step bar below a long open fold is out of reach (close the fold first); a stroke outside the visible
  part of a slice lands on the bar over the picture; a tool goes off when the step changes, and the next drag then moves the picture;
  the review queue changes the slice but does not move a zoomed view to the object.
- **Not verified:** the marks of the particles come from a software tool, the decisions of the review in Tutorial 15 too. A person who
  knows the data must repeat both. The file windows of the system are not in the videos; captions say so.

## 28. Masked work and mask clean-up (2026-12-30 and 2026-12-31, after 0.4.0)

Pull requests #23 and #24: less graphics-card work for masked predictions, bounded preview memory, a retry with smaller tiles,
size clean-up in physical units, a preview of removed objects and a tile estimate. Design, code ownership, benchmarks and
limits are in [CODEX-MASK.md](CODEX-MASK.md). Manual: chapter 9, "Clean the mask" and "Prediction in 3D".

One compatibility point to know: `THRESHOLD_RULE_VERSION` is now 2. A rule with a physical or box-extent minimum is written as
version 2; a plain voxel rule keeps version 1. From a code read, 0.4.0 refuses a version 2 rule when it makes the mask
(not confirmed by running 0.4.0). New optional fields in the project: `DatasetEntry::user_resolution_um`,
`ResultRef::mask_source_voxel_um` (`rvox-core/src/analysis.rs`).

Verified by Claude: no. Source: the pull request text and a code read.

## 29. Show method for a saved result (2026-12-31, after 0.4.0)

Pull request #25. **Step 5, Review > Show method** opens the read-only window **Saved result method**: recorded source, count
method and saved review state of the open scan's saved result. The manual now also explains the viewing project
(`.rvox.json`) and the analysis project (`.rvoxproj`) and how to move a study. Manual: chapters 1, 7 and 9.

| Part | Where |
|---|---|
| Summary from the result and its `provenance.json`, the window | `rvox-app/src/app/analysis/count/method.rs` (`Provenance`, `Summary`, `window`) |
| Button and dialog state | `rvox-app/src/app/analysis/count.rs`, `count/draft.rs` |
| Help topic | `count.review.method` in `rvox-ui-help/src/topics.rs` |

- No new file format, environment variable or test switch.
- Values that the stored record does not establish read **Unknown**. Current archives do not establish the loaded grid, spacing,
  step or crop; the source voxel size can be a placeholder. In blind mode names are hidden.
- The window describes the saved result, also when unsaved work or a draft is on the screen.
- The pull request reports 312 tests passed, 1 ignored, in `rvox-app` and `rvox-ui-help`.

Verified by Claude: no. Source: the pull request text and a code read.

## 30. Analysis recipes and project presets (2026-12-31, after 0.4.0)

Pull request #26. A recipe is a versioned file of analysis settings. The editor opens from **Project > New recipe from current
settings...**, **Open recipe...**, **Open project preset...**, or from **Show method > Create recipe...**. Manual: chapter 9,
"Analysis recipes".

| Part | Where |
|---|---|
| The recipe, unknown values, checks, JSON | `rvox-count/src/recipe.rs` (`Recipe`, `RecipeSettings`, `CompleteRecipe`, `ModelPin`) |
| Mask policy, methods text, recipe from a saved record | `rvox-count/src/recipe/mask.rs`, `recipe/protocol.rs`, `recipe/archive.rs` |
| Project presets | `rvox-project/src/presets.rs` (`ProjectStore::list_recipe_presets`, `read_recipe_preset`, `save_recipe_preset`) |
| Editor, menu, current settings, fill, fields, preset list | `rvox-app/src/app/analysis/recipe.rs`, `recipe/{bridge,fill,fields,presets}.rs` |
| Classifier check shared with loading | `rvox-forest/src/io.rs` (`validate_classifier`) |

Formats:

- **Recipe file** `.rvoxrecipe.json`, `recipe::VERSION` = 1: `version`, `title`, `settings` (`decimation`, `sampling`, `crop`,
  `intensity`, `mask`, `source`, `count`). Unknown fields are rejected. A missing value means unknown and never falls back to a
  project default. A file with another version is refused.
- A recipe with unknown values is a template (**Export template...**). `settings_id` exists only for a complete recipe; the
  title is not part of it.
- A classifier is pinned by saved version and the BLAKE3 digest of the file's bytes. The model is not embedded.
- **Presets**: folder `recipes/` in the project, made at the first save. File name from the title; the same title again gets
  `-2`, `-3` and so on, and nothing is overwritten. At most 1 MiB each. Published from a temporary file without replacing.
  `project.json` does not change, and older projects need no migration. A read-only project can open presets, not save them.

No new environment variable or test switch. The pull request also fixes the font setup for standalone development.

Not built (pull request): applying or replaying a recipe, portable embedded models, recipe history. The pull request reports
411 tests passed, 1 ignored.

Verified by Claude: no. Source: the pull request text and a code read.

## 31. Staged results and protected saves (2026-12-31, after 0.4.0)

Pull request #27. A count result is prepared apart and published only when complete. Cancel or a failed save leaves the
earlier result. Saving one of the two count tables keeps the unsaved changes of the other in the draft. CSV export protects
project folders and replaces the destination in one step. Manual: chapter 9.

| Part | Where |
|---|---|
| Staging and publication | `rvox-project/src/results.rs` (`PendingResult`, `ProjectStore::stage_result`, `publish_result`, `ResultLabels`) |
| Count and table check before publication | `rvox-count/src/store.rs` (`publish_result_in_mask`) |
| Count step, drafts, Run on all | `rvox-app/src/app/analysis/count.rs`, `count/draft.rs`, `count/job.rs`, `batch.rs` |
| CSV export (objects, comparison) | `rvox-app/src/app/analysis/export_csv.rs` |

- **On disk**: a result is written in `results/<dataset id>/.pending-<token>-*`, renamed to `results/<dataset id>/saved-<token>`,
  and then `project.json` is saved with the new reference. A retry uses the same `PendingResult`. Publication is refused when
  the scan or the earlier result changed in between.
- No new environment variable or test switch.
- Limits (pull request): a successful save still replaces the result; no history selector; no automatic cleanup of earlier
  result folders, so disk use grows; no power-loss guarantee. The pull request reports 408 tests passed, 1 ignored, and three
  store integration tests.

Verified by Claude: no. Source: the pull request text and a code read.

## 32. Check selected scans against a recipe (2027-01-01, after 0.4.0)

Pull request #28. In the recipe editor, **Check selected scans...** reports for each chosen scan the blockers and advisories,
the latest saved review status, the **Recipe grid** and the **Current load settings grid**. Voxels are not loaded, and neither
the recipe nor project results are changed. Manual: chapter 9, "Analysis recipes".

| Part | Where |
|---|---|
| Grid prediction and findings, no source data opened | `rvox-workspace/src/recipe_preflight.rs` (`RecipePlan`, `assess_scan`) |
| Header reading | `rvox-workspace/src/probe.rs` |
| Worker: headers, sampled fingerprint, exact classifier | `rvox-app/src/app/analysis/recipe/check_worker.rs` |
| Window | `rvox-app/src/app/analysis/recipe/check.rs` |
| Fingerprint | `rvox-project/src/fingerprint.rs` (`fingerprint`, existing) |

- No new file format, environment variable or test switch.
- The fingerprint samples the data. A match covers only the sampled data; for a linked header or anchor file, detached data or
  other slices are not covered. A changed fingerprint blocks; a missing or unavailable one is an advisory.
- Automatic per-scan thresholds stay pending until the scan's histogram exists. A classifier recipe needs the exact model
  registered in the project; **Check model file...** does not register it.
- `compare_repeat` in the same file compares an observed grid with an earlier one; a search found no caller in the program.
- Not built (pull request): applying and replaying a recipe. The pull request reports 440 tests passed, one graphics timing test
  ignored.

Verified by Claude: no. Source: the pull request text and a code read.

## 33. Quit asks first (2027-01-01, after 0.4.0)

Pull request #29. **File > Quit**, the window X and Alt+F4 open **Quit RVox?** with **Keep working** (default, also Esc),
**Quit**, **Save view as…** and, when possible, **Save analysis changes**. Saving keeps RVox open. Manual: chapter 7,
"Closing RVox".

| Part | Where |
|---|---|
| Guard, window, view save | `rvox-app/src/app/exit.rs` (`CloseGuard`, `RvoxApp::exit_prompt`, `save_view_project`) |
| What can be saved, warnings | `rvox-app/src/app/analysis/count/draft.rs` (`close_status`, `save_for_close`), `analysis/mod.rs`, `analysis/recipe.rs` (`close_status`), `analysis/train.rs` |
| Brush edit in progress | `rvox-ui-slice/src/viewer.rs` |

- **Save view as…** writes a viewing project. It holds the source data path, also in blind mode; the window warns. A view is not
  saved inside an RVox project folder.
- Analysis results, classifiers, recipes and measurements need their own save or export.
- No new environment variable. Automated exit stays available without the window (`close_without_prompt`, `approve_close`).
- The pull request reports 465 tests passed, 1 ignored; File > Quit, Esc and Keep working were run in an isolated UI tour, and the
  native close paths in tests with egui events. No tour file was committed.

Verified by Claude: no. Source: the pull request text and a code read.

## 34. Session recovery (2027-01-01, after 0.4.0)

Pull request #30. A background journal keeps a recovery copy of each running session. After an unclean exit, a start without an
input offers it, and **File > Recover session...** lists the copies: **Inspect**, **Recover**, **Leave for later**, **Discard…**.
Manual: chapter 7, "Session recovery".

| Part | Where |
|---|---|
| Journal: sessions, generations, checksums, locks | `rvox-session/src/recovery.rs` (`RecoveryStore`, `RecoveryJournal`, `RecoveryClaim`) |
| Controller, timing, window, folder choice | `rvox-app/src/app/recovery.rs` |
| One worker owns all journal input and output | `rvox-app/src/app/recovery/worker.rs` |
| What is kept and how it is restored | `rvox-app/src/app/recovery/snapshot.rs` |
| Training paint draft | `rvox-app/src/app/analysis/train/recovery.rs`, `rvox-labels/src/{volume,sparse_file,history}.rs` |

**What a copy holds**: view and transfer function, keyframes, crop regions, completed slice measurements, slice view, the link
to the analysis project, the applied mask rule, count and classifier settings, the recipe editor, completed training edits.
It holds no scan voxels and no project results. It does hold file paths of the scan and of the project.

**Storage and format**:

- Folder `recovery` under the RVox settings folder, or `RVOX_RECOVERY_DIR`.
- One folder `session-<16 random characters>` per process: `owner` (signature `RVOX recovery session v1`, holds the file lock),
  `snapshot-0.bin` to `snapshot-2.bin` (three rotating generations), chunk files shared between generations, `retired` marker.
- A manifest (magic `RVREC001`) has the generation, save time, payload length and a BLAKE3 digest for each 256 KiB chunk, and
  its own checksum. A damaged or unreadable generation falls back to an older one.
- Session data inside the journal has `VERSION` 1 and also checks `PROJECT_VERSION`.
- Publication goes through `pending.tmp` and a rename.

**Caps**: 64 MiB per copy; paint draft 200,000 labelled voxels in 1,024 occupied blocks of 32 x 32 x 32 (the last good copy is kept
when over); discovery looks at no more than 512 entries and 16 copies and reads at most 256 MiB.

**Timing**: after 5 s without a change; during continuous editing it aims to save within 15 s; completed measurements and brush strokes are
queued at once.

**Switches**: `RVOX_RECOVERY_DIR` (folder). `RVOX_TOUR_RECOVERY=1` turns recovery on in a tour, in the tour's settings folder;
without it a tour has no recovery. It is off in unit tests and with screenshot-and-exit. `RVOX_TEST_RECOVERY_CRASH_ROOT` is used
only by the crash test in `rvox-session`. No startup offer with a path, a phantom or `RVOX_ANALYSIS_PROJECT`.

**Behaviour**: a linked analysis project opens read-only. Sampled source content and loaded geometry are checked before edits
that depend on the data; if they differ, the copy is kept and RVox says what was not restored. Recovering from a fallback
generation, and recovered paint, keep the original entry until it is discarded.

**Limits (pull request)**: resuming interrupted jobs is deferred; unpublished results need the normal save; sampled checks can
miss changes outside the samples. The pull request reports 536 tests passed and two performance tests ignored over eight
crates, and three synthetic UI tours before the review fixes. No tour file was committed.

Verified by Claude: no. Source: the pull request text and a code read.

### Start after an unclean exit: two independent notices (from the author of #30, 2 January 2027)

The failed-run log notice of 0.4.0 ("RVox did not close correctly", with **Show the log**) and **Session recovery** are independent. The log notice can appear while recovery discovery runs. The recovery dialog hides the notice while it is open, and the notice can return when the dialog closes. The log and the selected recovery copy can come from different sessions. One start-up offer that includes **Show the log** is a possible follow-up; it is not built.

Recovery copies hold the paths of the scan, of an analysis project folder and, when present, of the saved viewing project. Each session rotates up to three generations. Copies have no age-based expiry. A normal quit retires the current journal after a successful save. A complete restore can retire the original after its verified replacement is written. Fallback restores, recovered paint and incomplete restores keep the original until the user discards it. Switches: `RVOX_RECOVERY_DIR` (normal start), `RVOX_TOUR_RECOVERY=1` (tours use the tour settings folder).

Mask rule versions: a rule with voxel-only limits stays at version 1. A limit in physical units (volume, sphere diameter, box side) is saved as version 2. RVox 0.4.0 opens such a project but refuses to rebuild the mask, and a save in 0.4.0 can drop fields that it does not know.
