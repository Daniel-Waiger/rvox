# Tour scripting: pictures and videos of RVox, made by RVox

A *tour* is a small text script. RVox runs it **while the normal program runs**: the script moves
a fake mouse cursor, clicks, drags, scrolls and types, and the program reacts exactly as if a
person did it (the events enter the program through eframe's `raw_input_hook`). While a tour runs,
the real mouse and keyboard are ignored, so a stray movement cannot disturb it.

A tour can take **screenshots** (whole window or a cropped part, with a `.json` file that says where
every control is in the picture) and record an **MP4 video**. Two more commands, `rvox annotate`
and `rvox compose`, turn the screenshots into numbered "1 - Mode selector" pictures and before / after
pictures for the user manual.

Contents: [quick start](#quick-start) - [how it works](#how-it-works) - [targets](#targets) -
[commands](#commands) - [finding target ids](#finding-target-ids) - [screenshots and videos](#screenshots-and-videos) -
[annotate](#rvox-annotate) - [compose](#rvox-compose) - [worked example](#worked-example) - [analysis screens](#tours-of-the-analysis-screens) - [troubleshooting](#troubleshooting)

## Quick start

```text
# 1. check a script (no window is opened)
rvox --tour docs/dev/tours/demo-phantom.tour --tour-check

# 2. run it; pictures, .json files and videos go into the output folder
rvox --tour docs/dev/tours/demo-phantom.tour --tour-out out/phantom

# 3. decorate a picture for the manual
rvox annotate out/phantom/phantom-measure.png --spec spec.json --out manual/measure.png
rvox compose  out/phantom/phantom-before-carve.png out/phantom/phantom-after-carve.png \
              --labels Before After --arrow --out manual/carve.png
```

A tour that runs to its end **fails** when the program logged an `ERROR` line while it ran. There
is no list of allowed errors: no tour needs one.

Command line of the tour:

| Option | Meaning |
|---|---|
| `--tour <script>` | Run this script. |
| `--tour-out <dir>` | Folder for everything the tour writes (default `tour-out`). Relative file names in the script (`shot`, `record`, `dump-targets`) are relative to it. |
| `--tour-check` | Only parse and validate the script (commands, argument types) and exit. Errors are printed as `file:line N: message` and the exit code is not 0. |
| `--tour-timeout <seconds>` | Longest time of the whole tour, 3600 at the start; 0 = no limit. After it the program stops with an error, also when its window does not react. |
| `--tour-frames <N>` | Debug: while recording, also save every N-th video frame as PNG in `<tour-out>/frames`. Use it to look at a video without a player. |

A run ends by itself when the script ends. The exit code is **0** when every step worked. If a step
fails or times out, the message names the line and what was being waited for, for example
`tour failed at line 75 (click text:Pointer): the text "Pointer" is not on the screen`, and the exit
code is not 0. Progress is printed to the console (`[tour] line 12: ...`). While a recording runs, the line also gives the time in the video (`[tour] line 12 @34.5s: ...`).

## How it works

* **Real input.** Pointer moves, button presses, the wheel, modifier keys, key presses and typed text
  are injected as egui events. `hold shift` + `drag` is a real Shift-drag (this is how carving works).
* **A clean, fixed window.** The window is 1600 x 900 points with `pixels_per_point = 1.0`, whatever
  the display scaling is, so the same script gives the same picture on every PC (change it with
  `window <w> <h>`). The tour does not read or write the user's settings, recent files or window
  position. It does not take the keyboard focus.
* **Deterministic time.** Every frame advances the clock by exactly `1 / fps` (default 30 fps), however
  long the frame takes to draw. Tooltips (which need the pointer to rest for half a second) and
  animations follow this clock, so videos are smooth and repeatable.
* **A fake cursor** is drawn on top of everything (the real cursor is not in screenshots). It moves
  with an eased curve, shows a coloured ring where a button is pressed (blue = left, orange =
  right, green = middle) and an amber "held" look while a button is down.
* **Waits are real.** `wait loaded`, `wait settled` and `wait target` wait for the program (they have
  time-outs in real seconds). A plain `wait 1.5` waits 1.5 seconds of *tour* time.

### The end of a tour

A tour works in the frames of the window. A frame that was asked for does not always come, so the
end of a tour does not depend on one:

* A tour that fails closes the window in the same frame. (Before 0.4.0 it asked for one more frame.
  When it failed in `wait target` that frame often did not come, also on a window in plain sight, and
  the program stayed until something drew the window again. One run stayed for 8.5 hours.)
* A watchdog thread (`crates/rvox-app/src/app/tour/watchdog.rs`), which needs no frame, ends the
  PROCESS with exit code 1 when the program is still there 15 seconds after a tour failed or 60 seconds
  after it passed, after `--tour-timeout`, and when the window worked on no frame for 300 seconds. The
  log then has its last lines, and a video that was being recorded is lost.
* A tour also fails when the window runs without being drawn for 20 seconds, because the controls
  of the script exist only in a window that is drawn.

**Minimised window, disconnected Remote Desktop session.** A tour works on a minimised window, also
its pictures (tried). What happens while a Remote Desktop session is disconnected was NOT tried. What
the code says: Windows may then send the window no request to paint. After 250 ms eframe
runs only the logic of the program and leaves the interface out, so the tour finds no control; it then
fails after 20 seconds with "the window was not drawn". If the graphics driver holds a picture back, the
watchdog ends the run. So: do not count on tours in a session that is disconnected.

## Script syntax

One command per line. Words are separated by spaces. `"..."` keeps spaces together (also inside a
word: `text:"Magic wand"`). Inside quotes `\"`, `\\`, `\n` and `\t` work.
A `#` at the start of a line, or `#` followed by a space, starts a comment. (`#ff8800` is a colour.)
Options are written `name=value`. Times are seconds, `1.5` or `1.5s`. Switches are `on` / `off`.
Names are not case sensitive (`Line`, `line`), except ids and quoted texts.

An unknown command, an unknown option or a wrong argument is an **error with the line number**;
nothing is ignored silently. All errors of a script are reported together.

## Targets

A *target* says where to point. Wherever a command takes `<target>`, use one of these:

| Form | Meaning | Example |
|---|---|---|
| `id` | A control by its help-topic id, or a region recorded by the program. | `render.mode` |
| `id@fx,fy` | The same, at a position inside it (fractions of its width and height, default `0.5,0.5` = centre). | `region.viewport@0.3,0.7` |
| `text:"Label"` | The visible text that is exactly "Label". Use it for controls that have no id. | `text:"Magic wand"` |
| `text[n]:"Label"` | The n-th match (1, 2, ...) in reading order, when the text appears several times. | `text[2]:"Line"` |
| `slice.xy:u,v` | A point on a slice image. `u,v` are **fractions of the whole image** (0,0 = top left, 1,1 = bottom right), so scripts do not depend on zoom or resolution. Also `slice.xz:` and `slice.yz:`. | `slice.xy:0.25,0.5` |
| `win:fx,fy` | Fractions of the window. | `win:0.5,0.9` |
| `by:dx,dy` | This many pixels to the right of and below the place where the pointer is when the move starts. Use it to drag a handle by a distance: `drag crop.handle.x-max by:60,20`. | `by:40,-20` |
| `px:x,y` | Window pixels. Last resort. | `px:120,40` |

The id of a control in the side panel that is scrolled out of sight comes into view first: the tour
turns the panel to it. A text does not.

A target that is not on the screen (hidden by another tab, a text that is scrolled out of sight, not drawn yet) is an
error that says so. Use `wait target <t>` first when something takes a moment to appear.
Text inside a scrolled panel counts only while it is visible.

### Regions recorded by the program

| Id | What |
|---|---|
| `region.window` | The whole window. |
| `region.menu`, `region.menu.file`, `.view`, `.tools`, `.help` | The menu bar and its buttons. |
| `region.tabs`, `region.tab.3d`, `region.tab.slice`, `region.tab.analysis` | The tab strip and its buttons. |
| `region.project` | The scans by group in the opened project line of the **Analysis** tab. |
| `region.start-page` | The start page of the **Analysis** tab (no project). |
| `region.datasets`, `region.compare` | The picture area with the table of all scans, and with the comparison. |
| `region.picture-bar` | The bar over the picture of the steps that work on the voxels. |
| `region.result.<step>` | The line of a closed, finished step: `project`, `mask`, `train`, `check`, `count`, `review`, `compare`. |
| `region.tool-mark` | The round mark of the active tool beside the pointer. |
| `region.side` | The side panel. `region.status`: the status bar. `region.timeline`: the wide timeline below the 3D view (**View** > **Wide timeline**). |
| `region.section.<name>` | The bar of a section or of a step: `dataset`, `render`, `colours`, `clipping`, `camera`, `measure`, `crop-region`, `movie`, `slice-view`; `project`, `mask`, `train`, `check`, `count`, `review`, `compare`, `all-scans`. |
| `advanced.<name>`, `count.by-hand` | The bar of a fold: `dataset`, `render`, `colours`, `clip`, `camera`, `crop`, `movie`, `slices`, `mask`, `train`, `count`, `compare`, `project`. |
| `region.central` | The area right of / above the panels. |
| `region.viewport` | The 3-D picture (tab 3D view, or a step that shows it). |
| `region.slice` | The slice area (tab Slices, or a step that shows slices). `region.slice.xy`, `.xz`, `.yz`: one slice pane (in the ortho layout, the three panes). `region.slice.readout`: the crosshair read-out of the ortho layout. |
| `region.tooltip` | The tooltip that is open at this moment. |
| `crop.handle.move`, `crop.handle.x-min` ... `crop.handle.z-max`, `crop.handle.turn-x`, `-y`, `-z` | The handles of the selected crop region that are in the 3-D view: the centre, the six sides, the knobs of the three rings. A `move` follows a target that moves, so do not drag one handle to another: use `by:`. |
| `region.window.export`, `.diagnostics`, `.log`, `.about`, `.help`, `.export-done`, `.error`, `.crop-save`, `.crop-done`, `.load-options`, `.system-check` | Open windows. |

Every control that has a help topic is also addressable by its topic id (for example `render.mode`,
see `rvox_ui_help::TOPICS`). `dump-targets` lists what exists right now.

## Commands

Commands that point at something first move the cursor there (eased, default 0.35 - 1.2 s depending on
the distance; `dur=` sets it) and then rest briefly, like a person would.

### Input

| Command | What it does | Example |
|---|---|---|
| `move <target> [dur=s]` | Move the cursor. Resting on a control shows its tooltip after half a second. | `move text:Ortho` |
| `click [<target>] [button=left\|right\|middle] [dur=s]` | Move, press and release. Without a target: click where the cursor is. | `click text:Line` |
| `double-click [<target>] [dur=s]` | Two quick clicks. | `double-click region.viewport` |
| `right-click [<target>] [dur=s]` | Right button. | `right-click slice.xy:0.5,0.5` |
| `mouse-down [button]`, `mouse-up [button]` | Press / release without moving, for sequences like press - `move` - `shot` - release. | `mouse-down` |
| `drag <from> <to> [via <p1> <p2> ...] [dur=s] [button=...]` | Move to `from`, press, move to `to` (through the `via` points on a smooth curve, for freehand shapes), release. `->` between the targets is allowed. | `drag slice.xy:0.2,0.5 slice.xy:0.8,0.5 dur=1.2` |
| `wheel [<target>] <notches> [dur=s]` | Turn the wheel. Positive = away from you (zoom in; previous slice), negative = towards you. Whole notches, evenly spread over `dur`. Without a target the cursor stays. | `wheel region.viewport 3 dur=0.8` |
| `key <combo> [count=n]` | Press a key: `Enter`, `Esc`, `Backspace`, `Delete`, `Tab`, `Space`, `Up`/`Down`/`Left`/`Right`, `PageUp`, `PageDown`, `F`, `1`, `F5`, ... with modifiers: `Ctrl+2`, `Shift+F`, `Alt+X`. | `key PageDown count=5` |
| `hold shift\|ctrl\|alt\|l\|space` | Keep a modifier, the L key or the space bar down (Shift-drag carves the 3-D volume, L-drag moves the light, Space moves the view while a tool is on). | `hold shift` |
| `release [shift\|ctrl\|alt\|l\|space\|all]` | Let it go. | `release shift` |
| `type "text" [rate=n]` | Type text into the focused field, `rate` characters per second (default 14). Click the field first. | `type "Left region"` |

### Waits

| Command | Waits for | Example |
|---|---|---|
| `wait <seconds>` | Tour time passes. | `wait 1.5` |
| `pause [seconds]` | Same, default 1 s. Reads better in a presentation. | `pause 2` |
| `wait loaded [timeout=s]` | The dataset has finished loading **and** its GPU upload is complete (default time-out 300 s). Fails with the load error if the load fails. | `wait loaded timeout=600` |
| `wait settled [timeout=s]` | No re-render is pending: nothing moves, the draft quality has gone back to final quality (default 30 s). Use it before a `shot`. | `wait settled` |
| `wait target <target> [timeout=s]` | The target exists (default 10 s). | `wait target text:"Export screenshot..."` |
| `wait gone <target> [timeout=s]` | The target is not on the screen (default 5 s). | `wait gone status.tool` |
| `wait frames <n>` | n frames. | `wait frames 3` |

### State actions

These change the program directly, without clicking. Use them for things not worth showing.

| Command | Meaning |
|---|---|
| `window <w> <h>` | Window size in points (640x420 up to 7680x4320). Waits until it is reached. |
| `open <path>` | Open a dataset folder, file or project. Follow it with `wait loaded`. |
| `phantom <n> [noise=<grey values>]` | Open the built-in phantom volume (n x n x n voxels, 8 to 1600; a size of 1500 needs 3.4 GB). `noise` adds noise of at most this many grey values, the same on every run. |
| `load-options [step=<n\|auto>] [cache=on\|off]` | Decimation step and cache use for the next load. |
| `reload` | Reload with the current load options. |
| `crash` | Stop the program with a panic, to test the run log and the message at the next start (`run-log.tour`). |
| `tab 3d\|slices\|analysis` | Switch tab. `datasets` and `compare` stand for the **Analysis** tab with the step **All scans** and **Compare**. |
| `step mask\|train\|check\|count\|review\|compare\|scans` | Show the **Analysis** tab with this step open. Without a project it leaves the start page. |
| `picture slices\|3d` | The picture of the open step. |
| `fold <name> open\|close` | Open or close the fold **Advanced** of a section or step (`fold render open`), or another fold by its id (`fold count.by-hand open`). |
| `plane xy\|xz\|yz\|ortho` | Slice plane or the orthogonal layout. |
| `slice <xy\|xz\|yz> <index>` | Slice index: a number, a percentage (`40%`) or `mid`. |
| `crosshair <x> <y> <z>` | Crosshair voxel (numbers, percentages or `mid`). |
| `tool pointer\|line\|freehand\|polygon\|wand` | Measuring tool. Go to the tab `slices` first: a tool goes off when its tab is not on the screen. |
| `tool-option [wand-tolerance=<n>] [wand-smoothing=<px>] [eight-connected=on\|off]` | Magic-wand options. Smoothing is 0 (off) to 10 pixels. |
| `list-view all\|label` | Measurement list view. |
| `label ["text"]` | Label for new measurements (no text clears it). |
| `clear-measurements` | Remove all measurements. |
| `render-mode composite\|mip\|minip\|average\|iso` | Render mode. |
| `quality <f>`, `sampling nearest\|linear`, `opacity <f>`, `lighting on\|off` | Render settings. |
| `light <azimuth> <elevation> [intensity]` | Direction of the light in degrees, as seen with the camera at that moment (azimuth -180..180, 0 = from the viewer, positive = from the right; elevation -90..90, positive = from above) and its brightness 0..3 (kept when not given). Put it after `camera` / `orbit`. The other light controls have ids: `render.light.space`, `.point`, `.distance`, `.ball`, `.presets`, `.reset`. | `light -45 45 1.5` |
| `intensity-window <lo> <hi>` / `intensity-window auto` | Window as fractions 0..1, or the automatic one. |
| `preset "<name>"` | Transfer-function preset (`Bone`, `Soft tissue`, `Hot metal`, ...). Unknown name: the error lists the valid ones. |
| `background <colour> [<colour2>]` | `black`, `white`, `grey`, `blue` or `#rrggbb`; two colours make a gradient. |
| `clip-box x0 x1 y0 y1 z0 z1` | Clip box as fractions 0..1. `clip-reset` undoes all cuts. |
| `cutting-plane off\|on\|from-view` | The extra cutting plane. |
| `camera front\|back\|left\|right\|top\|bottom\|iso\|slice\|fit` | Standard view or fit. |
| `orbit <yaw> <pitch>` | Orbit by degrees (positive = as if you dragged right / down). |
| `zoom <factor>` | Zoom about the middle of the viewport (2 = twice as big). |
| `projection perspective\|orthographic` | Camera projection. |
| `overlays [bbox=on\|off] [axes=...] [scale-bar=...]` | Overlays. |
| `section "<title>" open\|close` | Open or close a side-panel section by its title (`"Crop region"`). The section must be on screen, so switch to its tab first. For the steps of the **Analysis** tab use `step`. |
| `menu <File\|View\|Tools\|Help>` | Click a menu button (shown with the cursor). Then click an entry with `click text:"..."`; `close-menu` presses Esc. |
| `show export\|export-movie\|diagnostics\|system-check\|load-options\|log\|help\|about` | Open one of the program's windows. `close-windows` closes them all. |
| `recorder add-keyframe\|turntable [s]\|clear\|play\|stop\|time <s>` | The section **Movie**. |

### Presentation

| Command | Meaning |
|---|---|
| `caption "text" [pos=top\|bottom]` | A subtitle bar, at most two lines (longer text ends with an ellipsis), white on dark, readable on any background. `caption` with no text removes it. `pos=top` keeps it away from controls at the bottom. |
| `title "text" [sub="text"] [dur=s]` | A centred title card over the window, fades in and out (default 3 s). |
| `${NAME}` in any line | Replaced by the environment variable `NAME` before the line is read (backslashes become `/`). Use it for folders of one machine: `open ${RVOX_EXAMPLE_DATA}`. A variable that is not set is an error, also with `--tour-check`. Comment lines are not changed. |
| `text-scale <f>` | Size factor for captions and title cards from now on (0.5 to 3, start value 1). Use about 1.6 for a video that people see small, for example in a social media feed. |
| `panels [side=on\|off] [timeline=on\|off]` | Show or hide the side panel and the wide timeline (two items of the View menu). The wide timeline is off at the start. |
| `highlight <target> [dur=s] [wait=on\|off]` | An amber outline that pulses around a control or region (default 1.5 s, the script waits; `wait=off` continues at once). |

### Capture

| Command | Meaning |
|---|---|
| `shot <name> [crop=<t>[,<t>...]] [pad=N] [cursor=on\|off] [caption=on\|off]` | Save `<name>.png` and `<name>.json` in the output folder. Without `crop`: the whole window. With `crop`: the bounding box of the listed targets plus `pad` pixels (default 12). `cursor=off` / `caption=off` hide the fake cursor / the caption in this picture. |
| `record start <file.mp4> [fps=30] [quality=85]` | Start recording the window to an H.264 MP4 (Windows). Frames include cursor, captions and highlights. `fps` also sets the tour clock from now on. `quality` (1 - 100) sets the bitrate: 85 is sharp, 50 - 60 gives a much smaller file that is still easy to read. |
| `record pause`, `record resume` | Leave frames out, to cut a long wait from the video. The tour goes on. |
| `record stop` | Finish the file. (If the script ends first the recording is closed with a warning.) |
| `fps <n>` | Set the tour clock (5 - 60 fps) without recording. |
| `dump-targets <file.json>` | Write every target available right now (see below). |

## Updates in a tour

A tour never goes to the network for updates by itself. To show the update window, set the
environment variable `RVOX_UPDATE_FEED` to a JSON file of this computer before you start RVox.
The program then reads the list of releases from that file and uses no network. The file has
the form of the answer of the GitHub releases API:

```json
[{ "tag_name": "v9.0.0",
   "body": "## New in 9.0.0\n\n- A new thing. It does more.\n",
   "assets": [{ "name": "rvox-9.0.0-windows-x64.zip", "size": 75000000,
                "digest": "sha256:0000000000000000000000000000000000000000000000000000000000000000",
                "browser_download_url": "https://github.com/x/rvox-9.0.0-windows-x64.zip" }] }]
```

Rules:

* The addresses in the file are not used as paths. A download is read only from the folder of
  the feed file, under the fixed name `rvox-<version>-windows-x64.zip`. An asset `changes.json`
  is read from the same folder.
* The size and the SHA-256 in the feed must match the zip, or nothing is installed. With the
  made-up values above the window can be shown, but not installed.
* The window says that the list comes from a file, and shows the file name.
* The check at start runs in a tour when the variable is set (a tour starts from clean
  settings, so the check is always due). The window needs the Windows program named
  `rvox.exe` in a folder that you can write in; else it gives the reason in place of the offer.
* **Update now** really changes the folder of the running `rvox.exe`. Do this only with a copy
  of the program in a scratch folder.

```text
wait target update.now
shot update-window crop=update.now,update.later pad=300
click menu.help
click menu.help.whats-new
```

## Finding target ids

Put `dump-targets targets.json` after the screen you want to describe (after the `wait settled`):

```text
open D:/scans/sample
wait loaded
click region.tab.slice
wait settled
dump-targets targets.json
```

The file lists `targets` (ids with `x, y, w, h` in window pixels) and `texts` (every visible text with
its rectangle, usable as `text:"..."`). Ids ending in `.info` are the small "i" buttons.

## Screenshots and videos

`shot` writes two files. The `.json` next to the picture lists every control and region that lies
inside the picture, **in picture pixels** (clipped to the picture, with `"clipped": true` when a
control goes beyond the edge):

```json
{
  "image": "measure.png", "width": 1600, "height": 850,
  "window": [1600.0, 900.0], "crop": [0.0, 25.0, 1600.0, 850.0],
  "targets": [ { "id": "region.slice.xy", "x": 0.0, "y": 45.0, "w": 393.0, "h": 393.0, "clipped": false } ],
  "texts":   [ { "text": "Pointer", "x": 817.0, "y": 799.0, "w": 42.0, "h": 15.0, "clipped": false } ]
}
```

Tips for good pictures: put the pointer where nothing has a tooltip, for example `move win:0.5,0.044` (the empty
part of the tab bar; the status bar has tooltips at the right); `wait settled` before `shot`; use `caption=off cursor=off` for pictures
for the manual (the cursor is useful in videos, not in stills); `pad` gives the control some air;
`crop=region.tooltip,<control>` shows a tooltip with its control.

Videos are plain MP4 files made with the Windows H.264 encoder (maximum 4096 x 2304). One video frame
is written for every tour frame, so a 30 s video is 900 frames. Everything the script does between
`record start` and `record stop` is in the video, including the `shot` commands.

## rvox annotate

```text
rvox annotate <in.png> --spec <spec.json> --out <out.png>
```

Draws numbered callouts on a picture: a round numbered badge **outside** the control, a leader line with
an arrow head to the control and an outline box around the control. Colours have a dark casing and a
white ring, so they read on dark and on bright pictures. The badge position is chosen
automatically: a badge never covers the control it points at, another callout's control, another badge or a
leader line. The command prints the legend (`1 - Mode selector`) so that the manual text can be checked.

Spec file (JSON):

```json
{
  "sidecar": "measure.json",
  "accent": [255, 196, 40],
  "items": [
    { "type": "callout", "target": "text:Line",           "number": 1, "label": "Line tool" },
    { "type": "callout", "target": "region.slice.xy",     "side": "top", "box": true },
    { "type": "callout", "rect": [820, 120, 200, 30],     "side": "right" },
    { "type": "arrow",   "from": [400, 300], "to": [520, 260] },
    { "type": "arrow",   "from": [400, 300], "target": "text:Pointer" },
    { "type": "note",    "at": [20, 20], "text": "Press, drag, release" }
  ]
}
```

* `sidecar`: the `.json` written by `shot` (default: the picture's name with `.json`; a relative path is
  relative to the spec file). Needed when targets are named by id.
* **callout**: `target` (an id from the sidecar, or `text:Label` for a visible text) **or** `rect`
  `[x, y, w, h]` in picture pixels. Optional: `number` (default 1, 2, 3 ... in order), `side`
  (`left`, `right`, `top`, `bottom`: where the badge should go if there is room), `box` (outline box, default
  `true`), `label` (text drawn next to the badge; the manual usually carries the text instead).
* **arrow**: from a point to a point (`to`) or to a control (`target`, the head stops at its outline).
* **note**: a text in a dark box, top-left corner at `at`.
* `accent`: colour of lines and badges.

An unknown target is an error that names the item and lists similar ids.

## rvox compose

```text
rvox compose <a.png> <b.png> --out <out.png> [--labels "Before" "After"] [--arrow]
```

Puts two pictures next to each other (or one above the other when they are wide: average width / height
over 1.6), scaled to a common height (or width) without distortion and never enlarged beyond the
smaller original. `--labels` writes the two texts above the pictures; `--arrow` draws a large arrow from the
first to the second picture.

## Worked example

`docs/dev/tours/demo-scan.tour` (real scan) and `docs/dev/tours/demo-phantom.tour` (no dataset needed).
A short one, a "carving" tutorial with before / after pictures:

```text
window 1600 900
phantom 128
wait loaded
camera iso
wait settled

caption "Hold Shift and drag a face of the box to carve"
shot before caption=off cursor=off            # whole window, without cursor and caption

hold shift                                     # a real Shift + left drag on the box face
drag region.viewport@0.5,0.5 region.viewport@0.5,0.72 dur=1.2
release shift
wait settled
shot after caption=off cursor=off
caption
```

Then for the manual:

```text
rvox --tour carve.tour --tour-out out
rvox compose out/before.png out/after.png --labels Before After --arrow --out manual/carve-before-after.png
```

and a callout picture of the side panel (`spec.json` as above, names from `out/side.json`):

```text
rvox annotate out/side.png --spec spec.json --out manual/side-annotated.png
```

## Tours of the system check

`system-check.tour` (this computer as it is), `system-check-laptop.tour` (a faked small laptop: the offer, warnings, hard
limits in Load options) and `load-limits.tour` (a scan of 32 GB at full resolution). The last two need the scan of
`cargo run --release -p rvox-app --example make_large_scan -- <folder>` in `RVOX_LARGE_SCAN`. Their tops say how to run them.

## Tours of the analysis screens

`layout-tool-rules.tour` proves the rules for the tools (it fails when a tool is on or off against a
rule), and `layout-palettes.tour` shows the four palettes. Neither needs data.

These tours drive the analysis screens. Each says at its top how to run it:
`docs/dev/tours/analysis-project.tour`, `analysis-train.tour`, `analysis-count.tour`,
`analysis-compare.tour` and `analysis-predict3d.tour`. The train, count and predict3d tours use the
built-in phantom and need no project.
Their `m09-` shots are the pictures of chapter 9 of the manual: `docs/manual/tours/09.sh` copies
them to `docs/manual/img/09/`, joins the two draft shots and puts the numbers on `analysis-tab.png`.

`analysis-mask.tour` (methods, preview, clean-up, mask in use, 3D, clear) and `analysis-mask-train.tour`
(train and predict inside a mask) use the phantom. `analysis-mask-count.tour` counts the objects of a
mask, saves, runs all scans inside the mask and compares, on a new demo project.

`analysis-count-controls.tour` counts with a classifier that is not saved, on the phantom, and
drives the shape limits and the export of the object volume. `analysis-count-project.tour`
drives the surface rule, "Find all like these" with a clip box and the autosave, on a demo
project made with `--debris`; `analysis-count-draft.tour` then shows that the drafts are there
after a new start. `count-draft.png` is the two `m09-count-draft*` shots joined with
`rvox compose`.

`analysis-smooth.tour` shows "Smooth the result" on the phantom. `analysis-second-pass.tour` trains a
second pass on the scans of `cargo run --release -p rvox-app --example make_shells_scan -- <folder>`,
two scans of hollow objects that only their core tells apart; its top says how to run it.

`analysis-check-changed.tour` reproduces a trap of the second pass on a scan of thin hairs (the same tool with
`hairs` behind the folder) and cures it by painting. It fails when the warning of the step Check does not show,
or stays after the cure.

`analysis-propose.tour` finds groups on the phantom, merges and names them, shows them in 3D, uses them as
classes and trains. `analysis-propose-project.tour` proves on a new demo project that the groups are kept
with their scan and respect the mask.

`analysis-lock-hold.tour`, `analysis-lock.tour` and `analysis-lock-free.tour` run two programs
on one project; the top of `analysis-lock.tour` says in which order.

### The demo project

```text
cargo run -p rvox-app --example make_analysis_demo -- <folder> [--older] [--picks] [--debris]
```

It writes 12 small synthetic scans into `<folder>/scans` and a project `<folder>/demo.rvoxproj`
with the groups A, B and C, a stand-in classifier and the results of 10 scans. With `--older`
one result is not current. With `--debris` each scan also has 3 loose balls away from the
specimen. The folder must not hold a demo already. The project and tour
runs change it, so make a new one for each run.

### Environment variables

A tour cannot use the file dialogs of the system. These variables take their place. A normal
start does not need them.

| Variable | Meaning |
|---|---|
| `RVOX_ANALYSIS_PROJECT` | Open this project folder at start. When it does not exist, it is made there, with a smallest object of 100 um. `.rvoxproj` is added to the name when it is missing. |
| `RVOX_ANALYSIS_ADD_SCAN` | Add these scans to that project when they are not in it. Separate several paths as in `PATH` (`:` or, on Windows, `;`). The dialog **New analysis project** also starts with these scans. |
| `RVOX_COMPARE_DEMO` | Open this project when none is open. The value can be the project folder or the folder that the demo tool wrote. |
| `RVOX_SYSTEM_CHECK` | The system check in a tour: `first` (a new installation), `existing` (an older version ran here), `changed` (the line about other hardware), `quiet` (the limits of this computer, no window by itself). Without it a tour has the fixed load options of before and knows nothing of the computer, so its pictures are the same everywhere. |
| `RVOX_FAKE_SYSTEM` | Another computer, for example `card=6 cards=1 memory=16 threads=8 power=battery laptop=yes side=2048`. All names: `crates/rvox-system/src/fake.rs`. Only the numbers change; the program still uses the real card. |
| `RVOX_SETTINGS_DIR` | The folder of the settings file, for a normal start that must not touch the settings of the user. (A tour never does.) |
| `RVOX_RECOVERY_DIR` | The folder for recovery copies on a normal start. The default is `recovery` under the RVox settings folder. Tours ignore this variable. |
| `RVOX_TOUR_RECOVERY` | Set to `1` to enable recovery in a tour. Copies go in `recovery` under that tour's settings folder. By default, recovery is off in tours. |
| `RVOX_CACHE_DIR` | The folder of the volume cache. Set it for a tour that runs the system check: the check writes a file of 32 MB there. |
| `RVOX_PREDICTION_EXPORT` | **Export prediction** writes into this folder, which must exist, without the folder dialog. |
| `RVOX_OBJECTS_EXPORT` | **Export object volume** writes into this folder, which must exist, without the folder dialog. |
| `RVOX_OVERLAY_FACTOR` | For tests and tours only: make the colours of the 3-D view (the label overlay) with 1 voxel for this many voxels on each axis (2 to 8), as a full graphics card would. |

`analysis-project.tour` also uses `RVOX_TOUR_WORK`: the folder of the demo project. It makes a
second project in it. The project line shows the full path of the project folder under **Advanced**,
so keep that fold closed in pictures that go into the repository.

## Troubleshooting

| Message / problem | Cause and fix |
|---|---|
| `target "x.y" is not on the screen (use dump-targets ...)` | The id does not exist or its control is not drawn now (other tab, closed section, closed step, closed fold **Advanced**). Run `dump-targets` at that moment, or use `text:"..."`. |
| `the text "X" is not on the screen` | The text is scrolled out of the panel (only visible text counts) or has another spelling. Check `texts` in `dump-targets`. Close sections (`section "Dataset" close`) to bring controls into view. |
| `a text target that contains spaces needs quotes` | Write `text:"Magic wand"`, not `text:Magic wand`. |
| `the XY slice pane is not shown` | Slice targets only work where slices are on the screen (`tab slices`, `step train`), for the plane that is shown (`plane xy` or `plane ortho`). Give the tab one frame to switch: `wait settled`. The target follows the slice: for a drag that moves the slice itself, use `region.slice@x,y`. |
| `timed out after N s waiting for the dataset to finish loading and uploading` | The load is slow, or the 3-D upload did not finish. Raise `timeout=`. Where slices are on the screen, the GPU upload is not needed. |
| `the window could not be set to 1600x900` | The screen is smaller than the window. Use a smaller `window` size or a bigger screen. |
| A drag with the Pointer tool does not move the crosshair | The press started on a measurement (it selects it). Start on empty image. |
| Shift-drag does not carve | The start point must be on the box (the highlighted face). With a rotated camera a vertical drag may not move the face; orbit first or drag along the face's screen direction. Use `hold shift`, `move`, `shot` to see the highlighted face. |
| The wheel moves many slices | One wheel notch = one slice per event in the slice viewer; `wheel 5` = 5 events. |
| The picture shows a different state than expected | The picture is taken from the frame after the `shot` request. Use `wait settled` before it. |
| Videos differ a little between runs | Draft-to-final quality switching of the 3-D view uses the real clock (idle time after a movement). Everything else follows the tour clock. |
| Tooltip is missing | The pointer must rest on the control for 0.5 s: `move <t>` then `wait 1`. Only controls with a tooltip show one. |

## Known limits

* Windows only for video (MP4 uses the Media Foundation encoder).
* The script cannot drive native file dialogs (open / save): use `open`, `shot`, and the state commands.
* Targets exist only for what is drawn on screen; a control inside a closed menu or a collapsed section needs
  the menu / section opened first.
* One window size per tour step; changing it in the middle (`window`) pauses the script until it is reached.
