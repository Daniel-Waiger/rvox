# Menus and tools

This chapter is a reference of every item in the **File**, **View**, **Tools** and **Help** menus. The **Project** menu and the **Analysis** tab are in [Analysis](09-analysis.md). This chapter also lists the keyboard shortcuts and the command line. At the end it helps you when something goes wrong.

**In this chapter**

- [Menu bar](#menu)
- [File menu](#menu.file)
- [View menu](#menu.view)
- [Project menu and Analysis tab](#project-menu-07)
- [Tools menu](#menu.tools)
- [System check](#system)
- [Help menu](#menu.help)
- [Updates](#update)
- [Keyboard shortcuts](#shortcuts)
- [Command line](#cli)
- [If something goes wrong](#trouble)
- [Limits](#limits-07)

<a id="menu"></a>
## Menu bar

**In short:** The menu bar is at the top left of the window. It has five menus: **File**, **Project**, **View**, **Tools** and **Help**. Rest the pointer on an item to read a tooltip.

**Details**

Click a menu name to open the menu. Click an item to run it. Click outside the menu, or press `Esc`, to close it. A grey item cannot be used now.

![The menu bar with the five menus](img/07/menu-bar.png)

*The menu bar. The pointers show **File** (1), **Project** (2), **View** (3), **Tools** (4) and **Help** (5).*

<a id="menu.file"></a>
## File menu

**In short:** **File** opens data, saves projects, exports pictures, movies and volumes, and closes the program.

**Details**

![The File menu](img/07/menu-file.png)

*The File menu. The two grey items need an earlier export.*

| Item | Function |
|---|---|
| <a id="menu.file.open-folder"></a>**Open folder...** (`Ctrl`+`O`) | Opens a folder of slice files. A folder dialog opens. It starts in the folder of the last dataset. |
| <a id="menu.file.open-file"></a>**Open file...** | Opens one slice file or one volume file. The dialog shows "Images and volumes" (bmp, tif, tiff, png, jpg, jpeg, nrrd, nhdr, mhd, mha, raw, vol) and "All files". |
| <a id="menu.file.load-options"></a>**Load options...** | Opens the window with the options for the next load: decimation, memory, region and so on. See [Load options](01-get-started.md#load). |
| <a id="menu.file.open-recent"></a>**Open recent** | A list of datasets that you opened before. Click one to open it. The list keeps 20 entries. It shows "No recent datasets" when it is empty. |
| <a id="menu.file.open-project"></a>**Open project...** | Opens a viewing project file. For an analysis folder use **Project** > **Open project...**. |
| <a id="menu.file.save-project"></a>**Save project...** | Saves a viewing project file. See also [analysis projects](09-analysis.md#project). |
| <a id="menu.file.recover-session"></a>**Recover session...** | Shows recovery copies from interrupted sessions. See [Session recovery](#session-recovery). |
| <a id="menu.file.export-screenshot"></a>**Export screenshot...** | Opens the **Export** window for one image. See [Export window](04-flight-recorder-and-export.md#export). |
| <a id="menu.file.export-movie"></a>**Export movie / frames...** | Opens the **Export** window for a movie. |
| <a id="menu.file.play-last-movie"></a>**Play last movie in web browser** | Plays the last exported MP4 in your web browser. It is grey for an AVI file and before the first export. |
| <a id="menu.file.show-last-export"></a>**Show last export in folder** | Opens the folder of the last exported file. |
| <a id="menu.file.export-volume"></a>**Export volume** | A submenu with four formats. See below. |
| <a id="menu.file.quit"></a>**Quit** | Opens a confirmation before closing. See [Closing RVox](#closing). |

Loading is described in [Get started](01-get-started.md). A dropped folder or file opens as well (only the first one if you drop several).

![The Open recent submenu](img/07/menu-recent.png)

*Open recent shows the full path of each dataset.*

<a id="closing"></a>
### Closing RVox

**Version note.** This confirmation is in the development version after RVox 0.4.0.

**File** > **Quit**, the window X and Alt+F4 open **Quit RVox?**. Choose **Keep working** or press Esc to return. Choose **Quit** to close. The dialog warns about active work that quitting may interrupt. Quitting during **Run on all** stops the run and keeps finished results.

**Save view as...** writes a viewing project JSON containing the view and animation. It does not save analysis or measurements. The saved view includes a reference to the source data, even in blind mode. Separately, **Save analysis changes**, when available, saves supported project changes and drafts. Read the dialog's messages to see what was saved or needs attention. Use **Save result** in Count to publish a draft. Save a classifier and export or save a recipe separately. Export measurements to CSV before closing.

Saving does not close RVox. A cancelled or failed save leaves the dialog open. Active analysis operations can make saving analysis changes unavailable. Wait for them to finish or return to the analysis to address the warnings before quitting.

<a id="session-recovery"></a>
### Session recovery

**Version note.** Session recovery is in the development version after RVox 0.4.0.

After an unexpected exit, start RVox without opening a dataset or project. The **Session recovery** dialog lists available copies by save time. You can open it again with **File** > **Recover session...**. Copies from RVox sessions that are still running are hidden.

- **Inspect** shows what is in the selected copy. If RVox could not read one or more generations, it shows the newest verified copy.
- **Recover** opens the selected copy in the current RVox window if the window is free of other work. A linked analysis project opens read-only. Saved viewing projects, reviewed results and source files keep their contents.
- **Leave for later** closes the dialog and keeps the copy. To remove a copy, select **Discard…**, then confirm with **Discard recovery copy**.

RVox checks samples from the source files and checks the loaded grid before applying dataset-dependent edits such as measurements. A sampled check can miss changes between sampled regions. If the files or geometry differ, RVox keeps the original recovery copy and reports which parts could not be restored.

When you quit normally, RVox removes the current session's recovery copy. If the latest recovery save fails, RVox keeps the last good copy. After a complete restore from the newest generation, RVox removes the original only after it checks and saves a replacement.

Recovery copies do not expire with age. If some generations were unreadable when you recovered a verified copy, the original entry stays available after quitting. You can confirm its removal in **File** > **Recover session...**.

RVox keeps up to three generations of a recovery copy for each session. It normally saves changes after five seconds of idle time and aims to save within 15 seconds during continuous editing. RVox queues completed measurements and training brush strokes as soon as you finish them.

The copy can include a paint draft with up to 200,000 labelled voxels in up to 1,024 occupied blocks of 32 × 32 × 32 voxels. If a draft exceeds these limits, RVox reports the error and keeps the last good recovery copy until the draft is within the limits again. Recovered paint stays separate from the saved project. Its original recovery copy remains available after quitting, until you discard it.

In-progress jobs and unpublished analysis results need their usual save controls. Keep using **Save project...**, **Save analysis changes** and CSV export to keep work across a normal quit.

The copies are in the `recovery` folder under your RVox settings folder. Set the `RVOX_RECOVERY_DIR` environment variable before starting RVox to use another folder. Each copy holds up to 64 MiB of serialized session data. RVox reports a save error if a copy exceeds this limit.

A recovery copy can contain the paths to the dataset, the viewing project and the analysis project folder. It keeps these paths in blind mode. Share a recovery copy only if you can also share these paths.

### Projects

**In short:** A project file saves your viewing session, so that you can continue later. It does not hold the data and it does not hold measurements.

**Details**

A project file is a text file with the name `<folder>.rvox.json`. It stores:

- the path of the dataset and the load options (decimation, region and so on);
- the transfer function, with the five curves;
- the camera;
- the render settings: mode, quality, window, opacity, lighting, clipping box, cutting plane, background and overlays;
- the crop regions of the dataset;
- the movie: keyframes, **fps** and **Loop**.

A project does **not** store the slice view (plane, slice number, window of the slice), the measurements and labels, the size of the window and the open sections.

CAUTION: Export the measurements to a CSV file before you close the program. The project does not keep them. See [Measure](06-measure.md).

To save a project, click **Save project...**, choose a name and click **Save**. To open one, click **Open project...**, or drop the `.json` file on the window, or start `rvox project.rvox.json`. The program restores the settings and then loads the dataset again, with your view.

The project also stores the path of the dataset relative to the project file. When the data or the project moved, the program tries the stored path first. If it is not there, the program tries the relative path next to the project file. If both fail, the program shows "Could not open the dataset" and keeps your settings. Open the dataset by hand then.

To move a viewing project, copy the `.rvox.json` file and the dataset, including its scanner log when present. Keep their relative locations if you can. Check the voxel size and loaded decimation in [Dataset](01-get-started.md#dataset) after opening. **Auto** can choose a different grid on another computer.

A project of a newer program version still opens. Fields that the program does not know are ignored. Fields that are missing get default values. Use a separate project copy when testing an older RVox version.

### Export volume

**In short:** **Export volume** saves the loaded volume as a new file in a format that other programs read.

**Details**

The program saves the volume as it is in memory. If the program loaded the data with decimation or a region, the file has that smaller size. The window and the transfer function are not applied. A progress bar and a **Cancel** button show in the status bar.

| Item | Function |
|---|---|
| <a id="menu.file.export-volume.nrrd"></a>**NRRD (.nrrd)** | One file. Raw data, little endian, 8-bit or 16-bit. The voxel size is in micrometres. |
| <a id="menu.file.export-volume.mhd"></a>**MetaImage (.mhd + .raw)** | A text header and a data file with the same name and the extension `.raw`. The voxel size is in millimetres. |
| <a id="menu.file.export-volume.raw"></a>**Raw (.raw)** | Voxel data only, little endian, no header. You must know the size and the type. |
| <a id="menu.file.export-volume.tiff"></a>**TIFF stack (folder)** | One grey TIFF file for each slice in a folder, with names `<name>_0000.tif`. |

![The Export volume submenu](img/07/menu-export-volume.png)

*The four volume formats.*

If the full-resolution data is not loaded yet, the program shows "Wait until the full-resolution data has loaded before exporting." If no data is open it shows "Open a dataset first."

<a id="project-menu-07"></a>
## Project menu and Analysis tab

- **Project** makes, opens and closes an analysis project and adds scans to it. See [The Project menu](09-analysis.md#menu.project).
- The **Analysis** tab has the steps of an analysis, from training to the comparison of groups. See [The Analysis tab](09-analysis.md#analysis).

<a id="menu.view"></a>
## View menu

**In short:** **View** changes the camera, the overlays, the tab, the colours of the window and the panels.

**Details**

![The View menu](img/07/menu-view.png)

*The View menu.*

| Item | Function |
|---|---|
| <a id="menu.view.standard-views"></a>**Standard views** | A submenu: **Front**, **Back**, **Left**, **Right**, **Top**, **Bottom**, **Isometric** and **Slice direction**. **Slice direction** looks along the same axis as **Bottom**, so the two views give the same camera direction. |
| <a id="menu.view.fit"></a>**Fit to window** | Frames the whole volume. Shortcut: `F` or double-click in the 3D view. |
| <a id="menu.view.projection"></a>**Projection** | A submenu: **Perspective** or **Orthographic**. |
| <a id="menu.view.box"></a>**Bounding box** | Shows or hides the box around the volume. On by default. |
| <a id="menu.view.axes"></a>**Axes** | Shows or hides the X, Y and Z axes at the bottom left. On by default. |
| <a id="menu.view.scale-bar"></a>**Scale bar** | Shows or hides the scale bar at the bottom right. On by default. |
| <a id="menu.view.tab-3d"></a>**3D view** (`Ctrl`+`1`) | Shows the **3D view** tab. |
| <a id="menu.view.tab-slice"></a>**Slices** (`Ctrl`+`2`) | Shows the **Slices** tab. See [Slices](05-slice-view.md). |
| <a id="menu.view.tab-analysis"></a>**Analysis** (`Ctrl`+`3`) | Shows the **Analysis** tab. See [Analysis](09-analysis.md). |
| **Palette** | A submenu with the colours of the window. See [Palette](#menu.view.palette). |
| <a id="menu.view.side-panel"></a>**Side panel** | Shows or hides the side panel on the right. |
| <a id="menu.view.timeline"></a>**Wide timeline** | Shows the timeline of the **Movie** section below the 3D view, over its whole width. Off by default. It is grey on the other tabs. |

The three overlay items are the same settings as **Box**, **Axes** and **Scale bar** in the **Render** section, under **Advanced**. An export draws them into the picture. See [Overlays in exported pictures](04-flight-recorder-and-export.md#export-overlays).

**Standard views.** The camera turns to a fixed direction and keeps the distance. Use **Fit to window** after it. See [Camera](02-3d-view.md#camera).

![The eight standard views of the example data](img/07/views.jpg)

*Front, Back, Left, Right (top row); Top, Bottom, Isometric, Slice direction (bottom row).*

![The Standard views submenu](img/07/menu-views.png)

*The Standard views submenu.*

**Projection.** **Perspective** shows depth: far parts look smaller. **Orthographic** keeps parallel lines parallel. The first picture below is Perspective. The second is Orthographic.

![Before: Perspective. After: Orthographic.](img/07/projection.png)

*The same view in Perspective and in Orthographic projection.*

![The Projection submenu](img/07/menu-projection.png)

*The Projection submenu.*

**Side panel.** Hide it to give the picture the whole window. Show it again with the same item.

![Before: the side panel is shown. After: it is hidden.](img/07/panels.jpg)

*The window with and without the side panel.*

<a id="menu.view.palette"></a>
### Palette

**In short:** **Palette** sets the colours of the sections, of the steps and of new classes. Use **Colour-blind safe** when you do not see all colours.

**Details**

![The menu View with the submenu Palette](img/07/menu-palette.png)

*The submenu **Palette**.*

| Palette | Colours |
|---|---|
| <a id="menu.view.palette.standard"></a>**Standard** | Dim, matte colours. Each section and each step has its own. |
| <a id="menu.view.palette.safe"></a>**Colour-blind safe** | Dark forms of the colours of Okabe and Ito. Sections that are next to each other also differ without red, green or blue vision. |
| <a id="menu.view.palette.contrast"></a>**High contrast** | Dark, strong colours with white text. |
| <a id="menu.view.palette.grey"></a>**Grey only** | Greys only. Warnings and errors keep their colour. |

![The Analysis tab in the four palettes](img/07/palettes.jpg)

*The side panel of the **Analysis** tab in the four palettes.*

- The program keeps your choice for the next start.
- Colour is never the only signal. Each section has its name, each step has its number, and each warning has a sign and a text.
- One yellow is only for warnings, in all palettes.
- New classes get the colours of the palette. A class that you made before keeps its colour, also in a project. Change it with the [colour square](09-analysis.md#train.class.color).
- The colours of counted objects (picked, found, clump and so on) follow the palette at once.

<a id="menu.tools"></a>
## Tools menu

**In short:** **Tools** checks the system, shows the log and clears the cache.

**Details**

![The Tools menu](img/07/menu-tools.png)

*The Tools menu.*

| Item | Function |
|---|---|
| <a id="menu.tools.system-check"></a>**System check...** | Looks at the computer again and offers settings for it. See [System check](#system). |
| <a id="menu.tools.diagnostics"></a>**Diagnostics...** | Opens the **Diagnostics** window. See [Diagnostics](#diagnostics). |
| <a id="menu.tools.log"></a>**Show log** | Opens the **Log** window. See [Log](#log). |
| <a id="menu.tools.log-folder"></a>**Open log folder** | Opens the folder of the log files in Windows Explorer. See [Run log](#run-log). |
| <a id="menu.tools.clear-cache"></a>**Clear volume cache** | Opens the window **Clear volume cache?**. After you confirm, the program deletes all volumes that it saved on disk. |

**Clear volume cache.** The program saves each loaded volume in a cache folder. The next load of the same data is then very fast (under a second for the example data). The default folder is `%LOCALAPPDATA%\rvox\cache`. The limit is 50 GB, or the size that you took from the [System check](#system). When the limit is reached, the program removes old entries.

When you click the item, the window **Clear volume cache?** opens. It states the size of the cache, for example "This deletes all cached volumes (33.7 GB in 7 entries)." It also says that your datasets are not changed.

![The window Clear volume cache? with the buttons Clear cache and Cancel](img/07/menu-clear-cache.png)

*The confirmation window. The pointers show Clear cache (1) and Cancel (2).*

| No. | Control | Function |
|---|---|---|
| 1 | **Clear cache** | Deletes all entries. The status bar then shows "Cache cleared: N entries removed." |
| 2 | **Cancel** | Closes the window. The program deletes nothing. |

NOTE: After you clear the cache, the next load of each dataset reads the slice files again. This takes longer.

<a id="diagnostics"></a>
### Diagnostics window

**In short:** The **Diagnostics** window shows a report about your graphics card, your system and the program. Send it with a support request.

**Details**

<a id="diagnostics.copy"></a>**Copy** puts the whole report on the clipboard. <a id="diagnostics.refresh"></a>**Refresh** collects the data again. The **i** button opens this manual. While the program collects the data, the window shows "Collecting information ...".

![The top of the Diagnostics window](img/07/diagnostics.png)

*The top of the Diagnostics window: Copy, Refresh and the **i** button, then the first lines of the report.*

The report has these parts (the text in angle brackets depends on your PC):

```text
RVox diagnostics
================
Version:        0.1.0
OS:             windows x86_64
CPU threads:    40
Memory:         64.0 GB
Remote session: yes (RDP-Tcp#3)
Cache:          C:\Users\<name>\AppData\Local\rvox\cache (31129.7 MB)
Log file:       C:\Users\<name>\AppData\Local\rvox\logs\rvox-run_2026-12-29_14-03-05_4120.log

GPU adapters (5):
  [0] *selected* NVIDIA RTX A6000 | backend Vulkan | type DiscreteGpu | driver ...
  ...

This computer (System check):
  Kind: Workstation
  Processor: ..., 20 cores, 40 threads
  ...
Notes:
  - Running in a Remote Desktop (RDP) session: Windows usually hides the real GPU ...
```

| Line | Meaning |
|---|---|
| Version, OS, CPU threads | The program version and the computer. |
| Memory | The memory of the computer. |
| Remote session | "yes" in a Remote Desktop session. |
| Cache, Log file | The folders and the size of the cache. |
| GPU adapters | Each graphics adapter, its graphics API (Vulkan or Dx12), its type and its driver. `*selected*` marks the adapter that the program uses. |
| This computer | What the [System check](#system) finds: processor, memory, cards, drivers, displays, drives and power. |
| Notes | Warnings: no adapter was found, only a software renderer is available, or you use Remote Desktop. |

Send the report when the 3D view is black or very slow, when the program names no GPU, or when the program stops. The report holds the path of your user folder. You can remove it before you send the report.

<a id="speed-test"></a>
### Speed test

**In short:** `rvox diagnostics --benchmark` measures how fast your graphics card and your processor do the heavy work.

**Details**

Type the command in a command window. It prints the diagnostics report and then the speed test. The test makes its own data in the memory, so it needs no dataset and writes no files. It takes less than a minute. Add `--backend vulkan` or `--backend dx12` to compare the two graphics APIs. A step that your graphics card cannot do says "not possible" and gives the reason.

Sample output (your numbers will be different):

```text
Benchmark (synthetic data, less than a minute)
----------------------------------------------
Adapter:          NVIDIA RTX A6000 (Vulkan)

Volume upload to the graphics card
  8-bit           512 x 512 x 512, 128 MB:    5553 MB/s (23 ms)
  16-bit          512 x 512 x 512, 256 MB:    6010 MB/s (43 ms)

Test classifier: 100 trees, 4754 nodes, 3 classes, 4 features (the features of a new session)

Classification on the graphics card, tile 128 x 128 x 128 (median of 5)
  features              2.7 ms      770.7 million voxels/s
  forest               41.2 ms       51.0 million voxels/s
  label readback        2.0 ms       1015 MB/s   (2.0 MB, 1 byte per voxel)
  prob. readback       18.9 ms       1269 MB/s   (24.0 MB, 12 bytes per voxel)
  tile                 45.8 ms       45.7 million voxels/s   (features + forest + labels)

Classification on the processor, tile 96 x 96 x 96, 40 threads
  features             33.9 ms       26.1 million voxels/s
  forest               75.0 ms       11.8 million voxels/s
  both                108.8 ms        8.1 million voxels/s

Benchmark time: 2 s
```

| Line | Meaning |
|---|---|
| Volume upload | How fast a volume goes to the graphics card. This counts when you open a dataset. |
| features, forest | The two steps of the classifier, for one tile (a block of the volume). |
| label readback | How fast the class of each voxel comes back to the computer. |
| prob. readback | How fast the class probabilities come back. The program reads them for the uncertainty of small regions. |
| tile | The time for one tile, without the probabilities. More million voxels/s is faster. |

<a id="log"></a>
### Log window

**In short:** The **Log** window shows the latest lines of the log file of this run. Use it to see what the program did.

**Details**

The window shows the last 300 lines, with the newest at the bottom, and the path of the log file at the top, next to an **i** button. Each line has a local time, a type and a message. The types are STEP (something that you did), JOB (work in the background), INFO, WARN and ERROR.

![The lines in the Log window](img/07/log-window.png)

*Log lines: opening a dataset and sending it to the graphics card.*

The paths in the log lines hold your Windows user name. To send a log to other people, use [Save a report](#report). See [Run log](#run-log) for the files.

<a id="system"></a>
## System check

**In short:** The system check looks at your computer and offers settings that fit it. It also tells which part of the computer decides speed and quality. Nothing changes without a click, and nothing is sent anywhere.

**Details**

RVox opens the window at the first start. **Tools** > **System check...** opens it again, with new values. The check takes a few seconds. It writes one file of 32 MB into the cache folder and removes it. It does not do this when less than 2 GB is free.

![The window Set up RVox for this computer on a workstation](img/07/system-check.png)

*The offer on a workstation.*

| Part | Function |
|---|---|
| Heading | The kind of computer: **Laptop**, **Desktop** or **Workstation**. **Integrated graphics** or **Software rendering** appears when there is no separate card. |
| <a id="system.found"></a>What was found | The graphics, the memory, the processor and the drive of the cache. |
| <a id="system.details"></a>**Details** | All parts that RVox looked at, and the measured speeds. A part that Windows does not tell is "unknown". |
| <a id="system.offer"></a>Offered settings | The offered value, your value now and the reason. A warning sign marks a problem, for example a drive that is nearly full. |
| <a id="system.factors"></a>**What decides speed and quality** | Which part of the computer decides what, the setting that belongs to it, and what an upgrade brings on this computer. |

The buttons:

| Button | Function |
|---|---|
| <a id="system.use"></a>**Use these settings** | Takes all offered settings. |
| <a id="system.keep"></a>**Keep my settings** | Changes nothing. RVox does not ask again on this computer. |
| <a id="system.choose"></a>**Choose...** | Shows a check box for each setting. |
| <a id="system.again"></a>**Check again** | Looks at the computer and measures again. |
| <a id="system.cancel"></a>**Cancel** | Stops the measurement. The rules then use the usual values. |
| <a id="system.close"></a>**Close** | Closes the window. It appears when your settings are the recommended ones. |

`Enter` presses the button with the strong frame. After an update from an older version, that is **Keep my settings**.

**Choose settings**

1. Click **Choose...**.
2. <a id="system.tick"></a>Select the check boxes of the settings that you want.
3. <a id="system.edit"></a>Change a value in the column **Offered** if you want another one. This works for the settings that have no other place in the program: cache size, cards, tiles, colours in 3D and the pictures of the window.
4. Click <a id="system.use-ticked"></a>**Use the ticked settings**, or <a id="system.back"></a>**Back** to return to the full offer.

<a id="system.cache-folder"></a>**Cache folder...** selects another folder for the volume cache. The old folder stays as it is. Clear the cache first if you do not need it.

The load options count for the next load. Click **Reload with these options** in **Load options** to load the open dataset again.

![The window on a small laptop](img/07/system-check-laptop.png)

*The offer on a laptop with 6 GB of card memory, on battery (a simulated computer).*

<a id="system.changed"></a>
### The hardware changed

**In short:** When a part of the computer is a different one, RVox shows one line and offers the check.

**Details**

RVox remembers the graphics cards, their memory, the memory of the computer, the number of threads and the drive of the cache. When one of them changes, the line "The hardware changed. Run the system check?" appears above the status bar at the next start. This also occurs when a Remote Desktop session uses another graphics adapter. An update of RVox does not cause it.

| Button | Function |
|---|---|
| <a id="system.changed.run"></a>**System check...** | Opens the window. |
| <a id="system.changed.not-now"></a>**Not now** | Hides the line. RVox asks again only when the hardware changes again. |

<a id="system-rules"></a>
### The rules

**In short:** RVox makes each offer with a fixed rule. This table shows all rules.

**Details**

The last column says where a rule comes from. "Measured" rules come from tests on a workstation with two cards of 45 GB. "Reasoned" rules come from the needs of the program. They were not tested on such a computer.

| Setting | What decides | Rule | Basis |
|---|---|---|---|
| **Memory budget** | Card memory, memory | The smaller of two sizes. Card: its memory less 5 % and 1 GB, and of that 8/9 (the rest is for the colours in 3D). Memory: half of it without a reserve of 10 % (2 to 16 GB), because two volumes can be open for a moment. Integrated graphics: a third. DirectX 12: less than 4 GB. A card that is not from NVIDIA: the largest piece that its driver promises. | measured with 45 GB, reasoned for less |
| **Max dimension** | Card | The longest side that the card can hold. | from the card |
| **Decimation** | None | Auto: the finest step inside the memory budget and the max dimension. | from the program |
| **Loading quality** | Threads, drive of the cache | Best with 12 threads or more and a cache on a solid-state drive. Else Fast. | reasoned |
| **Threads** | Threads | Auto: all threads, 12 at most. More were not faster. | measured |
| **Preview size** | Threads, kind of graphics | 256 voxels with 16 threads or more and a separate card, 128 with 4 threads or less, else 192. | reasoned |
| **Cache** | Drive of the cache, free space | On. Off on a network drive, below 40 GB of free space, or when the drive writes less than 30 MB/s. | reasoned |
| **Cache size** | Free space | A quarter of the free space and the present cache together, 10 GB to 500 GB, and never less than the present cache. | reasoned |
| **Render quality** | Measured picture time | 2 when a picture of a large volume takes 100 ms or less with it, else 1, else 0.5. Not measured: 1, and 0.5 without a separate card. | measured with one card, reasoned for others |
| **Quality while moving** | Measured picture time | 1 when a picture takes 33 ms or less with it, else 0.5, else 0.25. Not measured: 0.5, and 0.25 without a separate card. | measured with one card, reasoned for others |
| **Cards for predictions** | Cards of one model, power | All cards of the model of the window's card. One card on battery. | measured with two cards |
| **Tiles at a time** | Kind of graphics, card memory | 3 with a separate card of 8 GB or more, 2 with less or with integrated graphics, 1 without a card. | 3 measured, 2 and 1 reasoned |
| **Colours in 3D** | Kind of graphics, card memory | As fine as the card takes. At most half resolution below 6 GB and with integrated graphics. | reasoned |
| **Pictures of the window** | Test of the window, power, kind of graphics | Do not wait for the screen, when the test worked and made a wait for the card at least twice as short, the computer is on mains power and the card is not software. Else wait. | measured in Remote Desktop with one card |

<a id="system-pictures"></a>
### Pictures of the window

**In short:** RVox can draw the window without waiting for the screen. Training and slice colours then wait less for the graphics card.

**Details**

Normally each picture of the window waits for the screen, and each question of the program to the graphics card waits too. With **Do not wait**, that stops. RVox then limits the number of pictures itself, to the rate of the screen. So the fan and the battery do not have more work.

RVox offers this only when a short test in the window worked and made the wait at least twice as short. RVox waits for the screen again while a laptop is on battery. It also does this after an error of the graphics card.

<a id="run-log"></a>
## Run log

**In short:** RVox writes one log file for each run. It records your steps, the work in the background, warnings, errors and a crash. The files stay on your computer for 7 days.

**Details**

The files are in `%LOCALAPPDATA%\rvox\logs`. To open the folder, use **Help** > **Open the log folder**. The name of a file has the date and the time of the start and the number of the process, for example `rvox-run_2026-12-29_14-03-05_4120.log`.

A file holds:

- At the top: the version, the system, the memory, the graphics cards and their drivers, the command line and the place of the settings.
- One line for each step: a tab, a section or a fold opened or closed, a tool on or off and why it is off, a button, a menu item, a new value (old and new), a window opened or closed, a file or a project, a paint stroke (class, slice and number of voxels).
- A start line and an end line for each job: load, training, prediction, count, mask, export, update check. The end line has the time and the result or the error.
- Warnings and errors. A loss of the graphics card and a shortage of its memory have the sizes of the data.
- After a crash: the message, the place in the program and the call stack.
- At the end of a normal run: "RVox ended normally".

A log never holds image data or label data. It does hold full file paths and the names that you type. RVox sends nothing to anyone.

The log does not record mouse movements, rotation, pan and zoom of the views, slice steps with the mouse wheel, or rows that you click in a table.

Each line goes to the file at once. So the file stays complete when the program stops suddenly. After a power failure or a system crash, the last fraction of a second can be missing.

At each start RVox deletes log files older than 7 days. If the folder still holds more than 200 MB, the oldest files go first. The file of a program that runs stays. The one file `rvox.log` of older versions gets a name of the new form and is deleted after 7 days too.

<a id="crash"></a>
### After a run that did not end normally

If a run ends with a crash, or you stop the program in the Task Manager, the next start shows a small message: **RVox did not close correctly the last time**. It appears at the bottom right. You can go on with your work while it is there.

| Control | Function |
|---|---|
| <a id="crash.show-log"></a>**Show the log** | Opens the log file of that run in a text editor. |
| <a id="crash.dismiss"></a>**Dismiss** | Closes the message. It does not come back for that run. |

<a id="report"></a>
### Save a report

**In short:** **Help** > **Save a report...** makes one zip file that you can send to the person who helps you.

**Details**

1. Click **Help** > **Save a report...**.
2. Keep <a id="report.keep-paths"></a>**Keep the full paths** off, unless the person who helps you needs the folder names.
3. Click <a id="report.save"></a>**Save...** and choose a place for the file. <a id="report.cancel"></a>**Cancel** closes the window.

The zip file holds the logs of the last 3 runs and the diagnostics text. When **Keep the full paths** is off, each folder in these copies is replaced by `<folder 1>`, `<folder 2>` and so on, and your Windows user name by `<user>`. File names stay. The same folder has the same number in the whole report. The logs on your computer do not change.

CAUTION: File names, label names and class names stay in the report. Read the files before you send them, if these names are confidential.

<a id="menu.help"></a>
## Help menu

**In short:** **Help** opens the manual, the list of mouse controls, the updates, the log folder, the report and the About window.

**Details**

![The Help menu](img/07/menu-help.png)

*The Help menu.*

| Item | Function |
|---|---|
| <a id="menu.help.manual"></a>**User manual** | Opens this manual in your web browser. The manual page has a search field. See [Search the manual](01-get-started.md#manual-search). |
| <a id="menu.help.mouse-controls"></a>**Mouse controls** | Opens the **Mouse controls** window. |
| <a id="menu.help.check-updates"></a>**Check for updates...** | Asks for a newer version and shows the result. See [Updates](#update). |
| <a id="menu.help.whats-new"></a>**What's new...** | Lists what changed in this version and in the older ones. It does not use the network. |
| <a id="menu.help.go-back"></a>**Go back to the previous version...** | Brings back the version from before the last update. It is grey when there is none. See [Go back](#update-go-back). |
| <a id="menu.help.log-folder"></a>**Open the log folder** | Opens the folder of the log files. See [Run log](#run-log). |
| <a id="menu.help.report"></a>**Save a report...** | Makes one zip file to send for help. See [Save a report](#report). |
| <a id="menu.help.about"></a>**About RVox** | Opens the **About RVox** window. |

**User manual.** The program looks for the manual in this order: the folder in the variable `RVOX_MANUAL_DIR`; the folder `manual` next to the program; the folder `docs/manual` two folders above the program. If it finds none, the status bar shows a warning, "The user manual is not installed", and the program opens the online copy.

Each **i** button in the program opens the manual at the page of its control.

<a id="help"></a>
### Mouse controls window

**In short:** The window lists all mouse and keyboard controls on one page.

**Details**

<a id="help.info"></a>The **i** button at the top opens this manual. The first part is for the 3D view. The second part is for the slices.

![The Mouse controls window](img/07/mouse-controls.png)

*The Mouse controls window.*

<a id="about"></a>
### About window

**In short:** The window shows the version of the program and your graphics card.

**Details**

It shows "RVox" with the version number, the short description, the priorities (load speed, clear errors, features) and the line "GPU: name (graphics API)".

![The About RVox window](img/07/about.png)

*The About RVox window.*

<a id="update"></a>
## Updates

**In short:** RVox looks for a new version once a day. You see what changed, and you decide. The version that you had is kept, so you can go back.

**Details**

RVox is a folder, not an installed program. An update changes the files in that folder. It works in the Windows download when you can write in the folder.

**What RVox asks, and when**

When RVox starts, it checks the time of the last check. After one day or more, it asks again. The window appears first; the check runs in the background.

- The list of versions comes from `api.github.com`. The download comes from `github.com` and its file servers. RVox contacts no other host for updates.
- The request holds the name and the version of the program. It holds nothing about you, your computer or your data. As with each web page, the server sees your network address.
- RVox uses the proxy of the Windows internet settings, or the variable `HTTPS_PROXY`. It does not read a proxy script.
- RVox uses the certificates of Windows. A certificate that your administrator added there is accepted.
- A check that fails at start is only written to the log. No window appears.

**The window Update RVox**

The window opens when a newer version exists. It shows your version, the new version, the size of the download and the changes. The changes are grouped by version, the newest first.

| Control | Function |
|---|---|
| <a id="update.now"></a>**Update now** | Downloads the new version and installs it. A bar shows the progress. |
| <a id="update.skip"></a>**Skip this version** | RVox does not offer this version by itself again. A newer version is offered. **Check for updates...** still offers it. |
| <a id="update.later"></a>**Later**, **Not now** | Closes the window. Nothing changes. |
| <a id="update.check-at-start"></a>**Check for updates at start** | On at first. Turn it off to stop the daily check. |
| <a id="update.cancel"></a>**Cancel** | Stops the download. Nothing changes. It is grey during the last short step, when the files are exchanged. |
| <a id="update.restart"></a>**Restart now** | Closes RVox and starts the current version. The open dataset opens again. |
| <a id="update.restart-later"></a>**Later** (after an update) | You go on with your work. The new version starts the next time. |
| <a id="update.download-page"></a>**Open the download page** | Opens the page with all versions in your web browser. It appears when RVox cannot do the work. |
| <a id="update.close"></a>**Close** | Closes the window. |

To update:

1. Click **Update now**. The bar shows the download.
2. Wait for the text "Version ... is installed".
3. Save your project and export your measurements.
4. Click **Restart now**.

CAUTION: **Restart now** closes RVox. Work that you did not save or export is lost.

RVox accepts a download only when its size and its SHA-256 checksum are the ones in the list of versions. The program is not code-signed, so RVox cannot check a signature.

NOTE: When an update cannot finish, RVox puts the old files back and tells you the reason. Close other windows that show files of the program folder, then try again.

<a id="update-go-back"></a>
### Go back to the previous version

**In short:** If something does not work in a new version, go back to the version that you had.

**Details**

1. Click **Help** > **Go back to the previous version...**. The window names both versions.
2. Click <a id="update.go-back"></a>**Go back**, or <a id="update.go-back.cancel"></a>**Cancel** to keep the present version.
3. Click **Restart now**.

RVox keeps one earlier version, in the folder `versions\previous`. When you go back, the newer version is kept there. So you can change again in the same way. After you go back, the daily check does not offer the newer version again. **Check for updates...** offers it.

<a id="update-not-starting"></a>
### If the new version does not start

**In short:** Start the earlier version from the folder `versions\previous`. It puts itself back.

**Details**

1. Open the folder that holds `rvox.exe`.
2. Open the folder `versions`, then the folder `previous`.
3. Double-click `rvox.exe` there. A window asks if this version must be the current one again.
4. Click <a id="update.make-current"></a>**Make it current**.
5. Click **Restart now**.

The command `versions\previous\rvox.exe update revert` does the same without a window. Use it when no window appears.

<a id="update-off"></a>
### For administrators

**In short:** You can turn updates off, and you can do all update steps on the command line.

**Details**

RVox does not check by itself, and does not change its folder, in these cases:

- The file `no-updates.txt` is next to `rvox.exe`. An empty file is sufficient.
- The environment variable `RVOX_NO_UPDATE` is set.
- The user cannot write in the program folder.
- The program file does not have the name `rvox.exe`.

**Check for updates...** then gives the reason and the button **Open the download page**.

The commands `rvox update check`, `rvox update install`, `rvox update revert` and `rvox update status` work without a window. See [Command line](#cli).

Several users can share one program folder. Only one RVox can change the folder at a time. A running RVox goes on working after an update; the new version starts the next time.

The program folder holds these folders after an update:

| Folder or file | Contents |
|---|---|
| `versions\previous` | The complete earlier version. |
| `versions\state.json` | Which version is where. |
| `versions\staging` | The download while it is checked. It is emptied after use. |

NOTE: Files of your own in the program folder stay where they are. Do not keep files of your own in the folders `manual` and `versions`: an update replaces them.

<a id="shortcuts"></a>
## Keyboard shortcuts

**In short:** One table lists all keys.

**Details**

| Key | Where | Function |
|---|---|---|
| `Ctrl` + `O` | Everywhere | Open folder |
| `Ctrl` + `1` | Everywhere | **3D view** tab |
| `Ctrl` + `2` | Everywhere | **Slices** tab |
| `Ctrl` + `3` | Everywhere | **Analysis** tab |
| `F` | 3D view | Fit to window (not while you type in a field) |
| `Esc` | Everywhere | Switch the active tool off, so that the mouse moves the view. It also cancels a shape that you draw. |
| `Esc` | Everywhere, no tool is on | Cancel a load that is running |
| `Space`, held | Everywhere, a tool is on | Move the view with a left drag. The tool stays on. |
| `Enter`, `Backspace` | Slices, polygon | Close the polygon, remove the last corner |
| Wheel, arrow keys, `PageUp`, `PageDown` | Slices | Step to the previous or next slice (pointer on the image) |
| `Ctrl` + wheel | Slices | Zoom |
| `Shift` + left drag | 3D view | Cut into the volume at a box face |
| `Shift` + double-click | 3D view | Undo all cuts |
| Arrow keys | Curve editor | Move the selected point by 0.005 |
| `Shift` + arrow keys | Curve editor | Move the selected point by 0.05 |

The mouse controls of the 3D view are in [3D view](02-3d-view.md#viewport). `Ctrl` is the command key on Windows.

<a id="cli"></a>
## Command line

**In short:** `rvox` also works without a window. Use it to render pictures and movies in a script.

**Details**

`rvox` without a command starts the window. `rvox PATH` starts the window and opens the dataset folder, the slice file, the volume file or the project (`.json`) at PATH. The option `--backend auto|vulkan|dx12` chooses the graphics API. Use `rvox --help` or `rvox COMMAND --help` for the options. The help of `render`, `turntable`, `info` and `play` names PATH (or the movie), `--out` and `--fps`.

| Command | Function | Example |
|---|---|---|
| `render` | Loads PATH, renders one picture and saves it to `--out` (`.png`, `.tif`, `.jpg` or `.bmp`). Default size 1280x960. | `rvox render D:\scan --out view.png --size 1920x1080 --mode mip --preset Bone --view iso` |
| `turntable` | Loads PATH and renders a turntable movie to `--out` (`.mp4` or `.avi`). `--seconds` is the time of one full turn (default 6). `--fps` is the frame rate (default 30). Default size 1280x720. | `rvox turntable D:\scan --out spin.mp4 --seconds 6 --fps 30 --preset Bone` |
| `info` | Prints facts about the dataset at PATH and the load. | `rvox info D:\scan` |
| `diagnostics` | Prints the diagnostics report. `--benchmark` also measures the speed of the graphics card and the processor (see [Speed test](#speed-test)). `--backend auto\|vulkan\|dx12` chooses the graphics API. | `rvox diagnostics --benchmark` |
| `demo` | Renders the built-in test volume. It needs no data. | `rvox demo --out demo.png` |
| `play` | Plays the MP4 movie in the web browser. `--no-open` only writes the player page and prints its path. | `rvox play spin.mp4` |
| `update check` | Says if a newer version exists, and what it brings. It installs nothing. | `rvox update check` |
| `update install` | Downloads and installs the newest version. It keeps the present one. | `rvox update install` |
| `update revert` | Goes back to the earlier version. | `rvox update revert` |
| `update status` | Prints the program folder, the versions in it and whether updates are possible. | `rvox update status` |

`PATH` is a dataset folder, a slice file in it, or a volume file. Options of `render` and `turntable`: `--out FILE` (required), `--size WIDTHxHEIGHT`, `--mode composite|mip|minip|average|iso`, `--preset NAME`, `--view front|back|left|right|top|bottom|iso|slice`, `--light AZIMUTH,ELEVATION` (direction of the light in degrees, for example `-45,45`), `--light-intensity X` (0 to 3, default 1), `--step N` (fixed decimation step, 1 is full resolution; the default is automatic) and `--no-cache`. `info` takes `--step` and `--no-cache`. A picture from the command line uses the preset **Greyscale** if you give no preset, the automatic window and all three overlays. The `render` command always draws the overlays and has no option to switch them off. The movie format comes from the extension: `.mp4` or `.avi`, quality 90.

Example of `rvox info` on the example data:

```text
Dataset:      110.26_5_0.25AI_4K_3.5um__rec
Folder:       D:/scans/example/REC
Slices:       1755 files, 4032 x 4032 px, U8, Bmp
Pixel size:   3.54152 um (from ...\110.26_5_0.25AI_4K_3.5um__rec.log)
Scanner:      (the model, from the log file)
loaded in 0.04 s (total 0.03 s, from cache, decimated 1/2)
Volume:       2016 x 2016 x 878 voxels, U8, 3403.1 MB
Voxel size:   7.08304 x 7.08304 x 7.08304 um
Physical:     14.28 x 14.28 x 6.22 mm
Source:       4032x4032x1755, decimation step 2
Intensity:    min 0 max 254 mean 4.6 sd 10.6
Auto window:  0.004 .. 0.271
Load time:    0.035 s total
Read:         0 files, 0.0 MB, 0 MB/s, 0 threads
From cache:   yes
```

A command that fails prints a line that starts with `error:` and returns a code that is not 0.

<a id="trouble"></a>
## If something goes wrong

**In short:** Read the message in the status bar or in the window "Something went wrong". Then look for the message below.

**Details**

The window "Something went wrong" has **OK**, **Copy message** and **Open log folder**. Use **Copy message** to send the text. The log has the same text.

![The window Something went wrong after a folder without slices](img/07/error-dialog.png)

*The window shows the reason in plain words. Here the folder has no slice files.*

**There is no 3D picture, or it is black**

1. Look at the right of the status bar. It shows the GPU.
2. Open **Tools > Diagnostics...** and read the **Notes**.
3. Update the graphics driver. Restart the program.
4. Try another graphics API. Start `rvox --backend vulkan` or `rvox --backend dx12`.

Messages: "No GPU backend is available: the program cannot draw 3-D views. See Tools > Diagnostics." and "The 3-D renderer could not start: ...". In a Remote Desktop session Windows often hides the real GPU. The program then uses a software adapter and says: "Only a software graphics adapter is available: 3-D rendering will be very slow." Use the computer directly, or a remote tool that keeps the GPU. After a driver reset the program says "The GPU device was lost ... Restart RVox".

**The program is slow**

- The first picture is a low-resolution preview. The full data follows. The 3D view shows "Sending full resolution to the graphics card ... n %" while it loads. For the example data this takes about 3.5 s.
- Lower **Quality while moving** in the Render section.
- Load the data with a larger decimation step. See [Load options](01-get-started.md).
- A software adapter is slow. See above.

**Out of GPU memory**

The message is "GPU out of memory uploading a ... volume (... MB) ... Load with a larger decimation factor." Open **File** > **Load options...**, raise **Decimation** or set a region, and click **Reload with these options**.

**A dataset does not open**

- "no slice stack found in ... (expected numbered images such as name_rec0000.bmp/.tif/.png/.jpg, at least 2)": the folder has fewer than 2 numbered slice files. Choose the folder that holds the slices.
- "... does not exist": the path is wrong, or the drive is not connected.
- A file type message, for example "NRRD encoding ... (only raw is supported; re-save uncompressed)" or "TIFF colour type ... (only 8/16-bit grey)": the program reads only the formats in [Get started](01-get-started.md).
- A load that takes too long: press `Esc` to cancel it. The program then keeps the low-resolution preview and the measuring tools stay off. Open the dataset again to get the full volume.

**An export fails**

The messages are in [Export window](04-flight-recorder-and-export.md#export): the 4096 x 2304 limit of MP4, the 1.9 GB limit of AVI, an empty path, and a preview that is not complete.

<a id="limits-07"></a>
## Limits

- The **Export** window opens at the top left of the program window. Move it if it covers a control.
- **Turntable** in the **Movie** section switches **Loop** on.
- The **Diagnostics** and **Log** windows show your Windows user name in paths.
- Before a dataset is open, a fixed decimation step can be too large for the graphics card. The slices then work, and the 3D view shows a message.
- The system check knows only what Windows tells. A drive behind a disk controller can show as "unknown kind" or "rotating".
- The `render` command always draws the overlays.
- Versions before 0.2.0 cannot update themselves. Download the new version by hand one time.
- RVox keeps only one earlier version.
- Updates from inside the program are for the Windows download only.

**See also**

- [Get started](01-get-started.md)
- [3D view](02-3d-view.md)
- [Movie and export](04-flight-recorder-and-export.md)
- [Tutorials](08-tutorials.md)
