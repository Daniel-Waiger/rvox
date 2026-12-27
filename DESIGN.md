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
- Flight recorder: camera / clipping keyframes, turntable generator, export
  as image sequence or MJPEG AVI.
- Volume export (raw + NRRD, TIFF stack).

### Housekeeping
- Project files (JSON): dataset, load options, transfer function, camera,
  render settings, animation.
- Settings and recent files; rotating log file; GPU diagnostics report.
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
| `rvox-proc` | Histogram, statistics, auto-window, downsampling, cropping, CPU slice extraction. |
| `rvox-tf` | Curve evaluation, LUT baking, presets, JSON, `.tf` import. |
| `rvox-camera` | Orbit / pan / zoom, arcball, fit, standard views, rays. |
| `rvox-render` | wgpu volume renderer and WGSL ray marcher; headless rendering. |
| `rvox-anim` | Keyframe interpolation, turntable, frame sampling. |
| `rvox-export` | PNG / TIFF, image sequences, MJPEG AVI, overlay burn-in. |
| `rvox-session` | Project files, settings, logging, diagnostics. |
| `rvox-ui-tf` | egui transfer-function editor and histogram widget. |
| `rvox-ui-panels` | egui panels (load options, render, clipping, timeline, info) and overlay painters. |
| `rvox-loader` | Progressive parallel load pipeline (uses dataset, decode, proc, cache). |
| `rvox-app` | The GUI application and headless command line. |
| `rvox-features` | Image features on the CPU (Gaussian, edge, blob, Hessian, structure tensor). The reference for the GPU. |
| `rvox-features-gpu` | The same features as wgpu compute shaders. |
| `rvox-forest` | Random forest: training and prediction on the CPU, classifier files. |
| `rvox-forest-gpu` | Random-forest prediction as a wgpu compute shader. |
| `rvox-labels` | Sparse brush labels with undo; label and object-id volume files. |
| `rvox-objects` | Connected components, distance map, watershed split, object measurements and rules, object table CSV. |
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
panels; `rvox-app/src/app/analysis/` joins both to the window (tabs Datasets and Compare,
sections Classifier, Features, Training, Pick and Count). The shared data types and the exact
numeric definitions are in `rvox-core/src/analysis.rs`. The GPU and the CPU path of the
classifier must give the same classes: `rvox-forest-gpu/tests/pipeline.rs` checks this.
`docs/dev/analysis-math.md` lists every formula.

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
- **The 3-D picture.** The card of the window reads the scan from the texture that the renderer
  draws (`textureLoad`, rounded back to the stored whole number, then the table of the
  processor) and copies the labels into the overlay texture. Other cards get their tiles from
  the processor, and their labels go through it to the overlay.
- **The file.** The labels also come back and a thread writes the label file, for the export and
  for the way back from the counted objects. The cards do not wait for it.
- **What stops it.** After an error of a card the others go on, and the general shader or the
  processor does what is left. A cancelled run says that it is not complete.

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
