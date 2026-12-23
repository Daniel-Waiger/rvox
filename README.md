<p align="center">
  <img src="docs/img/hero.png" alt="Volume rendering of a micro-CT scan in the Hot metal preset, showing the front of the specimen" width="900">
</p>

<h1 align="center"><img src="docs/img/icon.png" alt="" width="52" align="absmiddle"> RVox</h1>

<p align="center"><b>A fast GPU volume viewer for CT reconstructions, for people who work with Bruker SkyScan data.</b></p>

<p align="center">
  <img alt="Rust" src="https://img.shields.io/badge/language-Rust-b7410e">
  <img alt="Platform" src="https://img.shields.io/badge/platform-Windows%20first-0078d4">
  <img alt="License" src="https://img.shields.io/badge/license-MIT-green">
  <img alt="Status" src="https://img.shields.io/badge/status-early%20(v0.1)-orange">
</p>

*Embryo scan, 2016 x 2016 x 878 voxels, 7.08 um voxels, rendered by RVox (Hot metal preset).*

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

**3-D rendering.** A GPU ray marcher (Vulkan or DirectX 12, no OpenGL) with five modes: composite, MIP, MinIP, average and isosurface. It adds lighting, a clipping box and a cutting plane. A transfer-function editor has presets and imports CTvox `.tf` files.

![Four transfer-function presets applied to the same scan: Bone, Soft tissue, Hot metal and Translucent shell](docs/img/presets.png)

*The same scan with four presets: Bone, Soft tissue, Hot metal, Translucent shell.*

**Carving.** Hold Shift and drag a face of the clipping box to cut into the volume.

![The clipping box pushed down into the embryo scan, showing the inside of the specimen](docs/img/carving.png)

*Shift + drag pushes a box face in. Shift + double-click undoes all cuts.*

**Slice view with measurements.** Measure with a line (straight), freehand line, polygon or magic wand. The wand has a smoothing option for noisy scans. Each measurement gets an id, an xyz position and statistics. Labels are shared: one label is one structure, and many measurements can use it. The list shows per-label totals and a volume estimate, and exports to CSV.

![The Slice view tab with a measurement list next to the slice image, on the built-in synthetic phantom](docs/img/measure.png)

*Measurements on the built-in synthetic phantom: the list shows id, label, kind, slice, length, area and xyz.*

**Orthogonal views.** The XY, XZ and YZ planes side by side with a linked crosshair. You can measure in each view.

![Three orthogonal slices of the embryo scan with a linked crosshair and its coordinates](docs/img/ortho.png)

*Click in one view to move the crosshair in the other two.*

**Flight recorder.** Record camera and clipping keyframes, or generate a turntable. Export PNG or TIFF frames, or an AVI or MP4 movie.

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

RVox opens a SkyScan reconstruction folder (or any file in it): 8-bit BMP, 8/16-bit TIFF, PNG or JPEG slices. It reads pixel size and scan data from the `*_rec.log` file. It also opens raw volumes, NRRD and multi-page TIFF.

**Mouse controls in the 3-D view**

| Action | Result |
|---|---|
| Left drag | Orbit |
| Right or middle drag | Pan |
| Mouse wheel | Zoom at the cursor |
| Double-click or `F` | Fit to window |
| Shift + left drag on a box face | Cut into the volume |

In the Slice view, the wheel or arrow keys step through slices, Ctrl + wheel zooms, and middle or right drag pans. Help > Mouse controls lists them all.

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

Use `rvox <command> --help` for all options. The global option `--backend auto|vulkan|dx12` picks the graphics API.

## Documentation

- [User manual](docs/manual/README.md) - every menu and tool in eight chapters, with before and after pictures. In the program, an **i** button opens the manual at the topic. The manual page has a search field.
- [Intro video](docs/video/rvox-intro.mp4) - RVox in 30 seconds, without sound.
- [Tutorials](docs/manual/08-tutorials.md) - three step-by-step tutorials, each with a video: look at a dataset, measure a structure, make a movie.
- [DESIGN.md](DESIGN.md) - goals, conventions and structure.
- [docs/README.md](docs/README.md) - index of the documentation folder.

## Project layout

One Cargo workspace with 19 crates. Each crate has one job. The application depends on the layers below it.

```mermaid
graph TD
    app[rvox-app]
    ui[UI crates]
    gpu[Rendering and output]
    load[Loading]
    maths[Maths and measurement]
    core[rvox-core]
    app --> ui
    app --> gpu
    app --> load
    app --> maths
    ui --> maths
    ui --> core
    gpu --> core
    load --> core
    maths --> core
```

| Crate | Responsibility |
|---|---|
| `rvox-core` | Shared types and conventions: volume, camera, transfer function, errors, phantom |
| `rvox-dataset` | Find slice stacks, natural sort, SkyScan log parser |
| `rvox-decode` | Fast single-slice decoders (BMP, TIFF, PNG, JPEG) with decimation and ROI |
| `rvox-cache` | Memory-mapped on-disk volume cache |
| `rvox-formats` | Raw, NRRD and multi-page TIFF import; volume export |
| `rvox-proc` | Histogram, statistics, downsampling, cropping, CPU slice extraction |
| `rvox-loader` | Progressive parallel load pipeline |
| `rvox-tf` | Transfer-function curves, presets, JSON, CTvox `.tf` import |
| `rvox-camera` | Orbit, pan, zoom, standard views |
| `rvox-render` | wgpu ray marcher and headless rendering |
| `rvox-anim` | Keyframes and turntable maths |
| `rvox-export` | PNG, TIFF, image sequences, AVI and MP4 export |
| `rvox-measure` | Line, freehand, polygon and magic-wand measurements, labels, CSV |
| `rvox-session` | Project files, settings, logging, diagnostics |
| `rvox-ui-tf` | Transfer-function editor and histogram widget |
| `rvox-ui-panels` | Side panels and viewport overlays |
| `rvox-ui-slice` | Slice view and the Measure panel |
| `rvox-ui-help` | Shared help layer (tooltips) |
| `rvox-app` | The GUI application and the command line |

In the diagram, "UI crates" are `rvox-ui-tf`, `rvox-ui-panels`, `rvox-ui-slice` and `rvox-ui-help`; "Rendering and output" are `rvox-render`, `rvox-camera`, `rvox-anim`, `rvox-export` and `rvox-tf`; "Loading" is `rvox-loader` with `rvox-dataset`, `rvox-decode`, `rvox-cache` and `rvox-formats`; "Maths and measurement" are `rvox-proc` and `rvox-measure`. `rvox-session` sits beside them.

## Status and limits

- Early software (v0.1). Checked on a synthetic phantom and on one real embryo scan. Other scanners and data are untested.
- About 400 automated tests cover the crates. Windows is the first target; other systems are not tested.
- The user manual, the tooltips and the three video tutorials were made with one example scan. Windows file dialogs are described in words; a script cannot show them.
- There is no installer. Download the zip from the Releases page, or build from source. The program is not code-signed.
- The download was tested on Windows Server 2019 only. Windows 10 and 11 are expected to work, but are not tested.
- The program was tested with a discrete NVIDIA GPU only. Integrated graphics is expected to work, but is not tested: 3-D rotation is slower, and the volume uses the main memory of the computer. If the computer has 8 GB of memory or less, set a lower **Memory budget** in the load options.
- Load times on cold disks and network shares are not measured.

## License

[MIT](LICENSE), copyright 2026 Daniel Waiger.
