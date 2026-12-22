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
- Repository: `github.com/Daniel-Waiger/rvox` (private), branch `main`. Licence: MIT.

## 2. What it does today

| Area | State |
|---|---|
| Loading | SkyScan folders (BMP, TIFF, PNG, JPEG), preview pass, parallel decode, decimation, memory-mapped cache (`%LOCALAPPDATA%\rvox\cache`) |
| 3D view | Ray marching: composite, MIP, MinIP, average, isosurface. Clip box, Shift + drag on a box face carves into the volume |
| Colour | Transfer-function editor with histogram, presets, CTvox `.tf` import |
| Movies | Flight recorder with key frames, export to MP4 (H.264, Media Foundation), AVI, image sequence; "Play in web browser" |
| Slice view | XY / XZ / YZ / Ortho (linked crosshair), intensity window |
| Measure | Line, freehand, polygon, magic wand; shared labels with colours, rename, merge, per-label totals and a volume estimate; CSV / TSV |
| Help | 238 help topics: tooltips (3 lines at most, placed outside the panel) and "i" buttons that open the manual at the topic |
| Manual | `docs/manual`: 8 chapters in Simplified Technical English, about 170 pictures, 3 tutorials, 3 tutorial videos, single-page `index.html` |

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
cargo test --workspace                     # 471 tests on 2026-12-22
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
- To make the pictures of one manual chapter again: `bash docs/manual/tours/NN/make.sh`
  (set `RVOX`, `RAW`, and `DATASET` if the example dataset is in a different place).

## 5. Rules in force

1. **Commit and push each change as it is made.** One change, one commit.
2. **No Bruker files in the repository.** Tests use synthetic `.tf` data. Real CTvox
   files are read only through the environment variable `RVOX_CTVOX_TF_DIR`.
3. **The example dataset is read only.** Do not write into its folder. Do not state a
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
| Magic wand on noisy data | In work: smoothing option (see section 10) |
| Search in the manual | In work (see section 10) |
| Licence | MIT was selected without a decision from the owner. Confirm |
| Ids after Clear | Owner to decide if ids start again at 1 |
| NVIDIA driver update | Proposed for the original CTvox failures. Not done |
| Windows Media Player | Cannot play any video in the Remote Desktop session. Cause not found. RVox has "Play in web browser" as the workaround |
| Leftover folder | `../rvox-wt` holds a program copy and build logs. Safe to delete |

## 10. Work in progress on 2026-12-22

Requested by the owner, in this order:

1. A smoothing option for the magic wand.
2. The smoothing option in the manual (chapter 6, tutorial 2) and in tutorial video 2.
3. A search bar in the single-page manual.

Update this section and section 9 when the work is complete.
