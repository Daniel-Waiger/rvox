<p align="center">
  <a href="https://github.com/Daniel-Waiger/rvox"><img alt="Visits" src="https://hits.sh/github.com/Daniel-Waiger/rvox.svg?label=visits"></a>
  <a href="https://github.com/Daniel-Waiger/rvox/releases"><img alt="Downloads" src="https://raw.githubusercontent.com/Daniel-Waiger/rvox/badges/downloads.svg"></a>
  <a href="https://github.com/Daniel-Waiger/rvox/stargazers"><img alt="Stars" src="https://raw.githubusercontent.com/Daniel-Waiger/rvox/badges/stars.svg"></a>
</p>

<p align="center">
  <img src="docs/img/hero.png" alt="Volume rendering of a micro-CT scan in the Hot metal preset, showing the front of the specimen" width="900">
</p>

<h1 align="center"><img src="docs/img/icon.png" alt="" width="52" align="absmiddle"> RVox</h1>

<p align="center"><b>Fast GPU viewer for CT data.</b></p>

<p align="center">
  <img alt="Rust" src="https://img.shields.io/badge/language-Rust-b7410e">
  <img alt="Platform" src="https://img.shields.io/badge/platform-Windows%20first-0078d4">
  <img alt="License" src="https://img.shields.io/badge/license-MIT-green">
  <img alt="Status" src="https://img.shields.io/badge/status-early%20(v0.4)-orange">
</p>

*A micro-CT scan, 2016 x 2016 x 878 voxels, 7.08 um voxels, rendered by RVox (Hot metal preset).*

<p align="center">
  <a href="docs/video/rvox-intro.mp4"><img src="docs/video/rvox-intro.webp" alt="RVox in 30 seconds: 3D volume rendering, colour presets, carving, linked slice views, a magic-wand measurement and a turntable flight" width="900"></a>
  <br><sub>RVox in 30 seconds. Click the picture for the video file.</sub>
</p>

## Why it exists

The vendor's viewer for reconstructions kept failing to show data over a Remote Desktop Session. RVox replaces it.

The priorities, in this order:

1. **Load speed.** You see your data almost at once.
2. **Clear errors.** When something fails, RVox says what and why.
3. **Features.**

## What it does

**3-D rendering.** A GPU ray marcher (Vulkan or DirectX 12, no OpenGL) with five modes: composite, MIP, MinIP, average and isosurface. It adds lighting, a clipping box and a cutting plane.

![Four transfer-function presets applied to the same scan: Bone, Soft tissue, Hot metal and Translucent shell](docs/img/presets.png)

*The same scan with four presets: Bone, Soft tissue, Hot metal, Translucent shell.*

**Carving.** Hold Shift and drag a face of the clipping box to cut into the volume.

![The clipping box pushed down into the scan, showing the inside of the specimen](docs/img/carving.png)

*Shift + drag pushes a box face in. Shift + double-click undoes all cuts.*

**Slices with measurements.** Measure with a line (straight), freehand line, polygon or magic wand. The wand has a smoothing option for noisy scans. Each measurement gets an id, an xyz position and statistics. Labels are shared: one label is one structure, and many measurements can use it. The list shows per-label totals and a volume estimate, and exports to CSV.

![The Slices tab with a measurement list next to the slice image, on the built-in synthetic phantom](docs/img/measure.png)

*Measurements on the built-in synthetic phantom: the list shows id, label, kind, slice, length, area and xyz.*

**Orthogonal views.** The XY, XZ and YZ planes side by side with a linked crosshair. You can measure in each view.

![Three orthogonal slices of the scan with a linked crosshair and its coordinates](docs/img/ortho.png)

*Click in one view to move the crosshair in the other two.*

**Movies.** Record camera, clipping and light keyframes, or generate a turntable. Export PNG or TIFF frames, or an AVI or MP4 movie.

### New in version 0.4.0

**First start.** RVox checks your computer and suggests load and cache settings. Choose **Keep my settings** to leave your settings as they are. To see the recommendations again, open **Tools** > **System check...**.

**Three tabs.** Use **3D view** and **Slices** to inspect and measure a scan. In **Analysis**, open **All scans** for the old Datasets table. The six steps are **Mask**, **Train**, **Check**, **Count**, **Review** and **Compare**.

**From grey values to objects.** Use a [mask](docs/manual/09-analysis.md#analysis.mask) to count objects by grey value or to limit the classifier to part of a scan. In **Train**, try **Propose classes** to group similar voxels. Check the groups before you name them.

**Check the changes.** **Smooth the result** and **Second pass** can change a class even where you have no labels. In [Check](docs/manual/09-analysis.md#train.check.changed), click **Show changed voxels** to see where. If the check misses a change, use **Paint here** to add examples. Versions up to 0.3.0 cannot open a classifier with a second pass.

**One tool at a time.** A tool goes off when you go to another tab or step, `Esc` stops it, and the status bar shows which tool is on. **Palettes** (View menu) include one for colour-blind users.

### Lighting and analysis

Check some counts by hand on a scan you did not use for training. A high score on painted voxels can miss errors elsewhere.

**Light.** Set the direction and the intensity of the light: drag on a light ball, or hold `L` and drag in the 3-D view. The light can follow your view or stay fixed to the specimen, and it can be a point near the volume.

**Analysis project.** A project holds many scans in groups, the classifiers and the results. When you make a project, a calculator says how many voxels lie across your smallest object in each scan, and warns when that is too few to count or to measure.

**Train a classifier with a brush.** Paint a few strokes of each class on a slice. RVox learns from them (a random forest on image features) and colours the scan. Features and prediction run on the GPU; there is a processor fallback.

![The step Train after a training: painted strokes and the prediction on a slice of a synthetic scan](docs/manual/img/09/train.png)

*Three classes after some strokes on a synthetic demo scan. Strong colours are painted voxels, light colours are the prediction.*

**Count particles.** Count the objects of a class in a whole scan, or pick them in the 3-D view with a wand or a spray. Touching particles are split, clumps are counted by volume, and a review queue shows the objects that the program is not sure about. **Run on all** counts every scan of the project.

![The step Count with three picked objects in the 3-D view, on the built-in phantom](docs/manual/img/09/count.png)

*Three picked objects on the built-in phantom.*

**Compare groups.** One value for each specimen, plotted by group, with a rank test (Mann-Whitney or Kruskal-Wallis, exact p-values for small groups). The exported table says which classifier and which rules made each number.

![The step Compare: a dot plot of three groups, the test and the pair table, on a synthetic demo project](docs/manual/img/09/compare.png)

*A synthetic demo project with three groups. The numbers are examples only.*

**Software updates.** RVox looks for a new version once a day and shows what changed. You can update, skip a version, or go back to the version that you had.

## Speed

Test data: a 4 GB stack of 1000 BMP slices (2000 x 2000) on the development server.

| Step | Time |
|---|---|
| Preview on screen | about 60 ms |
| Whole stack read | about 1.1 s |
| Re-open from the cache | about 36 ms |
| Send the full volume to the GPU (the window stays responsive) | about 2.3 s more |

These times were measured with the files already in the operating system file cache. Cold-disk and network-share speeds are not measured yet.

## Get started

**Download:** get the zip file from the [Releases page](https://github.com/Daniel-Waiger/rvox/releases/latest), unpack it and start `rvox.exe`. Nothing is installed. The zip holds the program, the user manual and the licences.

**You need:** Windows 10 or later (64-bit) and a GPU with a Vulkan or DirectX 12 driver. Integrated graphics (for example Intel) is sufficient to run the program; a discrete GPU is recommended for large scans. The program is not code-signed: at the first start Windows can show "Windows protected your PC"; click **More info**, then **Run anyway**.

**Or build from source** with the [Rust toolchain](https://rustup.rs) (Rust 1.100 or newer, edition 2024):

```powershell
git clone https://github.com/Daniel-Waiger/rvox.git
cd rvox
cargo build --release
.\target\release\rvox.exe
```

**Open a dataset:** use File > Open folder (`Ctrl+O`), drag a folder onto the window, or pass the path:

```powershell
.\target\release\rvox.exe "D:\scans\my_scan\REC"
```

RVox opens a reconstruction folder (or any file in it): 8-bit BMP, 8/16-bit TIFF, PNG or JPEG slices. It reads pixel size and scan data from the log file of the scanner (`*_rec.log`). It also opens raw volumes, NRRD and multi-page TIFF.

**Mouse controls in the 3-D view**

| Action | Result |
|---|---|
| Left drag | Orbit |
| Right or middle drag | Pan |
| Mouse wheel | Zoom at the cursor |
| Double-click or `F` | Fit to window |
| Shift + left drag on a box face | Cut into the volume |

On the Slices tab, the wheel or arrow keys step through slices, Ctrl + wheel zooms, and a drag pans. While a tool is on, `Esc` stops it, and `Space` held down moves the view. Help > Mouse controls lists them all.

## Command line

RVox also works without a window.

| Command | What it does | Example |
|---|---|---|
| `render` | Render one image | `rvox render D:\scan --out view.png --size 1920x1080 --mode mip --preset Bone --view iso` |
| `turntable` | Render a turntable movie (`.mp4` or `.avi`) | `rvox turntable D:\scan --out spin.mp4 --seconds 6 --fps 30` |
| `info` | Print dataset information and load statistics | `rvox info D:\scan` |
| `demo` | Render the built-in phantom (no dataset needed) | `rvox demo --out demo.png` |
| `play` | Play an exported MP4 in your web browser | `rvox play spin.mp4` |
| `diagnostics` | Print the GPU and system report | `rvox diagnostics` |
| `update` | Check for a new version, install it, or go back | `rvox update check` |

Use `rvox <command> --help` for all options. The global option `--backend auto|vulkan|dx12` picks the graphics API.

## Documentation

> **New RVox 0.4.0 tutorials are coming next week (4 to 10 January 2027).**

- [Website](https://daniel-waiger.github.io/rvox/) - what the program does, the tutorials, the manual with a search, and what changed in each version.
- [User manual](docs/manual/README.md) - every menu and tool in nine chapters, with before and after pictures. In the program, an **i** button opens the manual at the topic. The manual page has a search field.
- [Intro video](docs/video/rvox-intro.mp4) - RVox in 30 seconds, without sound.
- [Tutorials](docs/manual/08-tutorials.md) - 13 step-by-step tutorials, each with a video: the viewer, the analysis from project to group comparison, and updates, sharing and speed.
- [Analysis chapter](docs/manual/09-analysis.md) - projects, training, counting, review and group comparison, with their limits.
- [docs/dev/analysis-math.md](docs/dev/analysis-math.md) - every formula of the analysis tools in plain words, with its place in the code.
- [DESIGN.md](DESIGN.md) - goals, conventions and structure.
- [docs/README.md](docs/README.md) - index of the documentation folder.

## Project layout

One Cargo workspace with 33 crates. Each crate has one job. The application depends on the layers below it.

```mermaid
graph TD
    app[rvox-app]
    ui[UI crates]
    gpu[Rendering and output]
    load[Loading]
    maths[Maths and measurement]
    analysis[Analysis]
    core[rvox-core]
    app --> ui
    app --> gpu
    app --> load
    app --> maths
    app --> analysis
    ui --> maths
    ui --> core
    gpu --> core
    load --> core
    maths --> core
    analysis --> core
```

| Crate | Responsibility |
|---|---|
| `rvox-core` | Shared types and conventions: volume, camera, transfer function, errors, phantom |
| `rvox-dataset` | Find slice stacks, natural sort, reader for the log file of the scanner |
| `rvox-decode` | Fast single-slice decoders (BMP, TIFF, PNG, JPEG) with decimation and ROI |
| `rvox-cache` | Memory-mapped on-disk volume cache |
| `rvox-formats` | Raw, NRRD and multi-page TIFF import; volume export |
| `rvox-proc` | Histogram, statistics, downsampling, cropping, CPU slice extraction |
| `rvox-loader` | Progressive parallel load pipeline |
| `rvox-tf` | Transfer-function curves, presets, JSON, `.tf` import |
| `rvox-camera` | Orbit, pan, zoom, standard views |
| `rvox-render` | wgpu ray marcher and headless rendering |
| `rvox-anim` | Keyframes and turntable maths |
| `rvox-export` | PNG, TIFF, image sequences, AVI and MP4 export |
| `rvox-measure` | Line, freehand, polygon and magic-wand measurements, labels, CSV |
| `rvox-session` | Project files, settings, logging, diagnostics |
| `rvox-ui-tf` | Transfer-function editor and histogram widget |
| `rvox-ui-panels` | Side panels and viewport overlays |
| `rvox-ui-slice` | Slice viewer and the Measure panel |
| `rvox-ui-help` | Shared help layer (tooltips) |
| `rvox-ui-analysis` | Panels of the analysis screens |
| `rvox-features`, `rvox-features-gpu` | Image features for the classifier, on the processor and as GPU compute shaders |
| `rvox-cluster` | Groups of voxels that look alike, without painting (e-means) |
| `rvox-forest`, `rvox-forest-gpu` | Random forest: training, and prediction on the processor and on the GPU |
| `rvox-labels` | Brush labels with undo; label and object volume files |
| `rvox-objects` | Connected objects, distance map, split of touching objects, measurements and rules |
| `rvox-pick` | Picking in the 3-D view: wand, spray, find similar |
| `rvox-project` | The analysis project folder: scans, groups, classifier versions, results |
| `rvox-stats` | Group comparison: rank tests, exact p-values, dot-plot layout |
| `rvox-workspace`, `rvox-train`, `rvox-count` | The open project, the training session and the count, for the screens |
| `rvox-update` | Software updates: check, checked download, install, go back |
| `rvox-app` | The GUI application and the command line |

In the diagram, "UI crates" are `rvox-ui-tf`, `rvox-ui-panels`, `rvox-ui-slice`, `rvox-ui-analysis` and `rvox-ui-help`; "Analysis" are the crates from `rvox-features` to `rvox-count` in the table, and `rvox-update` belongs to the application; "Rendering and output" are `rvox-render`, `rvox-camera`, `rvox-anim`, `rvox-export` and `rvox-tf`; "Loading" is `rvox-loader` with `rvox-dataset`, `rvox-decode`, `rvox-cache` and `rvox-formats`; "Maths and measurement" are `rvox-proc` and `rvox-measure`. `rvox-session` sits beside them.

## Status and limits

- Early software (v0.2). Checked on a synthetic phantom and on one real micro-CT scan. It was tested with the data and log files of one scanner family so far. The slice images are plain BMP, TIFF, PNG or JPEG files, which other systems write too; the reader for the log file of the scanner is the part that is specific to one maker. Readers for other systems can be added.
- About 1090 automated tests cover the crates. Windows is the first target; other systems are not tested.
- Tests on Windows included reduced copies of real scans with bright objects. Check counts by hand on your own data, especially for faint or touching objects.
- The classifier uses the grey values as they are stored: reconstruct all scans of one analysis project with the same settings.
- The user manual and the tooltips were written with one example scan first. The 13 video tutorials use example scans: tutorials 1 to 4 use reduced copies of two scans, and tutorials 5 to 13 use 12 regions of one other scan. Windows file dialogs are described in words; a script cannot show them.
- There is no installer. Download the zip from the Releases page, or build from source. The program is not code-signed.
- The download was tested on Windows Server 2019 only. Windows 10 and 11 are expected to work, but are not tested.
- The program was tested with a discrete NVIDIA GPU only. Integrated graphics is expected to work, but is not tested: 3-D rotation is slower, and the volume uses the main memory of the computer. The system check at the first start offers settings for such a computer; its rules for them are reasoned, not tested.
- Load times on cold disks and network shares are not measured.

## License

[MIT](LICENSE), copyright 2026 Daniel Waiger.
