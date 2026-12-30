# RVox — design

RVox is a GPU volume viewer for CT reconstructions (slice stacks
first), written in Rust. It is an original program: it does not reuse
code, artwork or UI layout from any existing viewer.

**Priority order: (1) load speed, (2) reliability and clear errors, (3)
features.** A user must see their data within about a second of opening a
dataset, on local disk or a network share.

## 1. Features

### Loading — the top priority
- Open a reconstruction folder (or any file in it): `*_rec0000.bmp`
  style stacks of 8-bit BMP, 8/16-bit TIFF, PNG or JPEG slices.
- Pixel size and scan parameters read from the log file of the scanner (`*_rec.log`;
  the reader knows the Bruker SkyScan log, the only one tested so far).
- **Two-pass progressive load**: a coarse preview volume (longest edge about
  192 voxels, read with row/slice skipping) is shown first; the full target
  resolution replaces it when ready.
- **Fast decoders**: uncompressed BMP and uncompressed TIFF are read straight
  from the file into the volume (no generic image decoding, no per-slice
  allocation), decimating while reading.
- **Parallel I/O** on a dedicated thread pool sized for the storage.
- **Decimation on load** (auto-fit to a memory budget and the GPU 3-D texture
  limit, or a fixed factor) and optional region of interest.
- **On-disk cache**: after the first load the decimated volume and its
  histogram are stored as one memory-mappable file; re-opening is near instant.
- Histogram computed during the load, not in a second pass.
- Cancel at any time; progress reporting; load statistics (MB/s, time to
  preview, time to full).
- Other inputs: raw + dimensions, NRRD, multi-page TIFF.

### Rendering
- GPU ray marching (wgpu: Vulkan or DirectX 12, no OpenGL).
- Modes: composite (transfer function), maximum / minimum intensity,
  average (X-ray like), isosurface.
- Gradient-based Phong lighting, jittered sampling, early ray termination,
  opacity correction, quality slider, reduced quality while interacting.
- Clipping box and one arbitrary cutting plane.
- Perspective / orthographic camera, orbit / pan / zoom, standard views.
- Overlays: bounding box, orientation axes, scale bar.
- Orthogonal slice views (XY, XZ, YZ) computed on the CPU.

### Transfer function
- Curves for opacity, red, green, blue, luminance over a histogram backdrop.
- Built-in presets and colour maps; save / load as JSON.
- Best-effort import of `.tf` transfer-function files of another viewer.

### Output
- Screenshot (PNG / TIFF) at any resolution.
- Movie (section "Movie"): camera / clipping keyframes, turntable generator, export
  as image sequence or MJPEG AVI.
- Volume export (raw + NRRD, TIFF stack).

### Housekeeping
- Project files (JSON): dataset, load options, transfer function, camera,
  render settings, animation.
- Settings and recent files; one run log for each run (steps, jobs, crashes; 7 days); GPU diagnostics report.
- Headless command-line mode: render a dataset to an image, benchmark loading.

## 2. Structure

Cargo workspace, one crate per responsibility. Library crates depend only on
`rvox-core` unless noted.

| Crate | Responsibility |
|---|---|
| `rvox-core` | Frozen shared types and conventions (volume, dataset, options, transfer function, camera, render settings, animation, project, errors, phantom). |
| `rvox-dataset` | Find slice stacks in a folder; natural sort; reader for the log file of the scanner. |
| `rvox-decode` | Fast single-slice decoders with decimation and ROI. |
| `rvox-cache` | Memory-mapped on-disk volume cache. |
| `rvox-formats` | Raw / NRRD / multi-page TIFF import; volume export. |
| `rvox-proc` | Histogram, statistics, auto-window, downsampling, cropping, CPU slice extraction, automatic thresholds and the bit mask of a threshold rule. |
| `rvox-tf` | Curve evaluation, LUT baking, presets, JSON, `.tf` import. |
| `rvox-camera` | Orbit / pan / zoom, arcball, fit, standard views, rays. |
| `rvox-render` | wgpu volume renderer and WGSL ray marcher; headless rendering. |
| `rvox-anim` | Keyframe interpolation, turntable, frame sampling. |
| `rvox-export` | PNG / TIFF, image sequences, MJPEG AVI, overlay burn-in. |
| `rvox-system` | What the computer has (`System`), the rules of the system check (`rules`) and the limits of the load options (`limits`). |
| `rvox-session` | Project files, settings, logging, diagnostics. |
| `rvox-ui-tf` | egui transfer-function editor and histogram widget. |
| `rvox-ui-panels` | egui panels (load options, render, clipping, timeline, info) and overlay painters. |
| `rvox-loader` | Progressive parallel load pipeline (uses dataset, decode, proc, cache). |
| `rvox-app` | The GUI application and headless command line. |
| `rvox-features` | Image features on the CPU (Gaussian, edge, blob, Hessian, structure tensor). The reference for the GPU. |
| `rvox-features-gpu` | The same features as wgpu compute shaders. |
| `rvox-forest` | Random forest: training and prediction on the CPU, classifier files. |
| `rvox-forest-gpu` | Random-forest prediction as a wgpu compute shader. |
| `rvox-cluster` | e-means clustering (groups of similar rows without a teacher), and Lloyd's k-means to compare with. |
| `rvox-labels` | Sparse brush labels with undo; label and object-id volume files. |
| `rvox-objects` | Connected components, clean-up of bit masks, distance map, watershed split, object measurements and rules, object table CSV. |
| `rvox-pick` | Picking in the 3-D view on the CPU: first visible voxel, 3-D wand, spray, find similar. |
| `rvox-project` | The analysis project folder: scans, groups, classifier versions, results, lock. |
| `rvox-stats` | Group comparison: summaries, rank tests, dot-plot layout. |
| `rvox-workspace` | The open analysis project for the screens: rows of the scan table, groups, values for the comparison. |
| `rvox-train` | Training session: samples from labels, live training, prediction of a scan on the GPU or the CPU. |
| `rvox-count` | Count from a label volume, the picker of the 3-D view, the object table, result files. |
| `rvox-ui-analysis` | egui panels of the analysis screens. No file access and no GPU. |
| `rvox-update` | Software updates from inside the program: check, checked download, install, go back. Used by `rvox-app`. |

Build waves: 13 leaf crates in parallel, then `rvox-loader`, then `rvox-app`.

The analysis crates (from `rvox-features` to `rvox-stats`) are libraries without a window.
`rvox-workspace`, `rvox-train` and `rvox-count` put them together; `rvox-ui-analysis` draws the
panels; `rvox-app/src/app/analysis/` joins both to the window (the Analysis tab: the project line,
the steps Mask to Compare, and All scans). The shared data types and the exact
numeric definitions are in `rvox-core/src/analysis.rs`. The GPU and the CPU path of the
classifier must give the same classes: `rvox-forest-gpu/tests/pipeline.rs` checks this.
`docs/dev/analysis-math.md` lists every formula.

### How classes are proposed

"Propose classes" of the step Train (`crates/rvox-train/src/propose.rs`): 262 144 random voxels of the
scan or of the mask, their features from the graphics card, standardised, then e-means
(`rvox-cluster`). The result is a `Proposal` (`groups.rs`): centres, the table of the groups, and
how the features were standardised. `Predictor::of_groups` makes a classifier of it that gives each
voxel its nearest centre, so slices, the 3-D picture and a run over a whole scan use the code of the
trained classifiers, with `scan/centres.wgsl` in place of `scan/forest.wgsl`. `seed_voxels` chooses the
few voxels that become painted labels. Nothing trains by itself.

### How a prediction of a whole scan runs

`rvox_train::classify_scan` (`crates/rvox-train/src/scan/`) is the one way for the 3-D
prediction, the count from a classifier and "Run on all".

- **Tiles.** Cubes of 128 voxels on the grid of the scan, cut to the wanted box, in one list.
  With a `Focus` the tiles in the clip box and near the middle of the picture come first; the
  window moves the focus while the run goes on.
- **Cards.** Each graphics card has a thread with 3 tiles in flight and takes the next tile when
  one is done. A second card takes part only when it is the same model: two models may round
  the features differently, and the class of a voxel must not depend on the card.
- **On the card.** Features (`rvox-features-gpu`), then the forest (`scan/forest.wgsl`), which
  gives labels only. It packs a node into 8 bytes, works on blocks of 4 x 4 x 4 neighbours and
  stops a voxel when the trees that are left cannot change its class. `rvox-forest-gpu` stays
  the reference (slices, probabilities, uncertainty, forests too large for the packed form);
  `crates/rvox-train/tests/scan.rs` checks that both give the same labels, voxel for voxel.
- **Two passes.** With "Use the neighbours: Second pass" a tile has up to 256 voxels on a side and
  2 are in flight. The first pass is made for the tile and up to 28 voxels around it: 32 trees give
  the votes, which stay on the card. `compute_votes_to_buffer` of `rvox-features-gpu` smooths them
  with the ordinary feature code, and the second forest (the same shader, with `scan/context.wgsl`)
  sees these values and the image features that are there already. `tests/scan_second.rs` checks
  the classes against an untiled reference. The training is in `rvox-train/src/second.rs`.
- **The 3-D picture.** The card of the window reads the scan from the texture that the renderer
  draws (`textureLoad`, rounded back to the stored whole number, then the table of the
  processor) and copies the labels into the overlay texture. Other cards get their tiles from
  the processor, and their labels go through it to the overlay.
- **A card without room for the overlay.** The overlay texture is then reduced by a whole factor
  per axis (2 to 8, the smallest that can be made). `rvox-render` reduces what its callers send
  (`rvox_core::LabelReduction`: the label of the highest rank in a block); a run that fills the
  overlay brings each tile back, reduces it on the processor and sends it, with tiles that are a
  multiple of the factor on a side. The label file stays at full resolution.
- **The file.** The labels also come back and a thread writes the label file, for the export and
  for the way back from the counted objects. The cards do not wait for it.
- **What stops it.** After an error of a card the others go on, and the general shader or the
  processor does what is left. A cancelled run says that it is not complete.

### The window: tabs, sections, colours, tools

- Three fixed tabs (`Tab` in `rvox-app/src/app.rs`). `app/side.rs` draws the side panels of 3D view
  and Slices in the groups Look and Tools; `app/analysis/steps.rs` draws the Analysis tab: the start
  page, the project line, the steps, and the bar over the picture. The picture area of the Analysis
  tab follows the open step (`Step::picture`), and the user can look at the other one
  (`Analysis::view`). Code that asks "are slices on the screen" uses `shows_slices()` and
  `shows_volume()`, not the tab.
- Colours: `palette.rs` is the only table. Four palettes; the one in force is a global value, because
  the panels ask for a colour by name. Tests hold the distance of every colour from the warning
  colour, also for three kinds of colour-blindness.
- `rvox_ui_help::WARN` is the only warning colour. Draw a warning with `warn_line` or
  `paint_warn_line`: they add the sign.
- The fold Advanced is `rvox_ui_help::advanced(ui, "key", ...)`. The open folds are in the settings.
- Tools: `tools.rs` has the rules without a window (one tool at a time, what switches it off, the
  space bar); `app/tool_rules.rs` reads and clears the tool state of the screens. A new tool needs an
  entry in `ToolKind`, its place in `tool_is_home`, and its off switch.

### How a part of the volume is cut out (section "Crop region")

A crop region is a named box, cylinder or freeform outline that can be turned. Its voxels are
saved as a scan of their own, a *substack*.

- **Units.** A region is stored in micrometres from the corner of voxel (0, 0, 0) of the volume
  (`rvox_core::CropRegion`: centre, size, three angles, shape). So it stays in its place when the
  scan is loaded again at another resolution. The turn is `Rz * Ry * Rx`: first about X, then Y,
  then Z of the volume. The angles are the stored value, and the matrix is made from them, so the
  numbers on the screen and in the info file repeat the region exactly.
- **Freeform.** The outline is drawn on the screen and pushed along the lines of sight, between a
  near and a far limit. In the frame of the region z is the view direction and the outline lies
  in the middle plane. With a perspective camera the lines of sight meet in the eye: the shape
  stores the eye, and the outline grows with the depth. So the region holds what was inside the
  outline on the screen, at each depth.
- **One geometry, two users.** `rvox-core/src/crop.rs` has the frame, the point test, the
  bounding boxes and the spans of a straight row of voxels. The cut uses the spans, so the cost
  does not grow with (voxels x outline points). The shader has its own short form of the point
  test: three rows of a matrix, and for a freeform region a mask picture of the outline that
  changes only when the outline does. A drag of a handle sends a few numbers to the graphics card
  and never makes a texture. Without a region that hides something, a pipeline without this code
  is used (as for the label overlay).
- **Cut** (`rvox-proc/src/cut.rs`). A `CutPlan` says how each voxel of the substack is found:
  - *Copy*: the axes of the region lie along the axes of the volume (no turn, or turns by 90
    degrees). The edges go to the nearest voxel borders and voxels are copied without arithmetic.
    "Keep the original voxels" is a copy too: the smallest upright box around the region.
  - *Resample*: any other turn. The new stack has the axes of the region and the voxel size of the
    source (the smallest edge, when the edges differ); each voxel is a trilinear mean of 8.
  - Voxels outside the shape or outside the volume are 0. At most 8 threads take slices from one
    counter; each slice is written once.
- **Source.** The volume as loaded, or the slice files at full resolution when the volume was
  loaded reduced. A copy reads the files in slabs of at most 1 GB. A resampled region needs its
  upright box in memory; it is refused when the free memory is too small.
- **Files.** One new folder for each region: TIFF slices, a short log with the voxel size, and
  `crop-info.json` with the numbers that repeat the crop. An `Unfinished` folder, as in the other
  exports: a cancel or an error deletes it. The info file has the name of the scan, never a path.
- **Where regions live.** `rvox-app/src/croplist.rs` (list, selection, undo), saved in the project
  file of the viewer (`Project::regions`). Regions belong to a dataset: opening another one puts
  them aside, and they come back with their dataset while the program runs.
- **Screen.** `rvox-app/src/crophandles.rs` picks and drags the handles, without a window;
  `rvox-app/src/app/crop.rs` and `app/crop/` have the section, the drawing and the save job.

## 3. Conventions (see `rvox-core/src/lib.rs`)

- Voxel index `x + nx * (y + ny * z)`; z = slice index, y = image row (0 = top).
- Volume coordinates `uvw` in `[0,1]^3`; world space centred, longest physical
  edge = 1.0; `world = (uvw - 0.5) * world_size`.
- Camera looks down -Z in view space, +Y up, depth 0..1.
- Intensity normalised to `[0,1]`; LUT output is straight-alpha linear RGBA.
- Decimated size is always `Dims::decimated(step)` (ceiling division); the
  step is always `LoadOptions::resolve_step`.
- Errors: `rvox_core::Error` / `Result`. Never panic on bad input files.
- Long operations take a `CancelToken` and report through `Progress`.

## 4. Rules for contributors (agents)

1. Edit only files inside your own crate directory. `rvox-core`, the
   workspace `Cargo.toml` and other crates are read-only. If a core type is
   missing something, work around it locally and say so in your report.
2. Use only dependencies already listed in your crate's `Cargo.toml`. If one
   more is truly essential, add it to your own crate's `Cargo.toml` with an
   explicit version and report it.
3. The `target` directory is shared and builds take a lock: always build and
   test with `-p <your-crate>` (never `--workspace`), and expect short waits.
4. Public API: documented, small, and stable. Put a usage overview in the
   crate-level doc comment of `lib.rs` — later crates are written by reading it.
5. Tests: unit tests for every public function, using
   `rvox_core::phantom` and temp folders. `cargo test -p <crate>` and
   `cargo clippy -p <crate>` must pass with no warnings.
6. No `unsafe` unless it is essential for performance or FFI, and then with a
   safety comment and a test.
7. Windows first (paths with spaces, long paths, network shares), but no
   Windows-only code where a portable version is as good.
