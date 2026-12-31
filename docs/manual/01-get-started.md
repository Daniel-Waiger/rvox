# Get started

This chapter shows the RVox window, how to open a dataset and what the program does while it loads the data. It explains the **Dataset** section, the **Load options** window, the three tabs, the status bar and the error messages. Read it first. The other chapters use the words and the window parts that you learn here.

## In this chapter

- [What RVox is](#what-rvox-is)
- [The window at a glance](#the-window-at-a-glance)
- [The first start](#first-start)
- [Open a dataset](#open-a-dataset)
- [What happens while a dataset loads](#what-happens-while-a-dataset-loads)
- [Dataset section](#dataset)
- [Load options](#load)
- [The three tabs](#tabs)
- [The side panel](#layout)
- [Status bar](#status)
- [Error messages](#dialog)
- [Tooltips and the "i" button](#tooltips-and-the-i-button)
- [Search the manual](#manual-search)

## What RVox is

RVox is a viewer for CT data on Windows. It shows a dataset as a 3D volume and as flat slices, and it lets you measure on the slices. It uses the graphics card to draw the volume, so that a large dataset opens in a short time.

## The window at a glance

**In short:** The window has a menu bar at the top and three tabs below it. A large picture is on the left and a side panel is on the right. A status bar is at the bottom.

**Details**

The window has the same parts on all tabs. The side panel shows other sections on each tab. The three pictures of the window show the built-in phantom: a ball with a rod, a cube and a dense ball in it. Most other pictures in this manual show the example dataset: a 2016 x 2016 x 878 voxel volume with a voxel size of 7.08 µm. A specimen in a container is in that volume.

![The 3D view tab: the menu bar, the tab strip, the 3D view, the two groups of the side panel and the status bar, each with a number](img/01/window-3d.jpg)

*The **3D view** tab with six numbered parts.*

| No. | Part | Function |
|---|---|---|
| 1 | Menu bar | The menus **File**, **Project**, **View**, **Tools** and **Help**. See [Menus and tools](07-menus-and-tools.md). |
| 2 | Tab strip | Switches between **3D view**, **Slices** and **Analysis**. See [The three tabs](#tabs). |
| 3 | 3D view | The picture of the volume. You turn, move and zoom it with the mouse. See [The 3D view and the mouse](02-3d-view.md#viewport). |
| 4 | Group **Look** | The sections that change how the data looks. See [The side panel](#layout). |
| 5 | Group **Tools** | The sections with tools and with the movie. |
| 6 | Status bar | Shows messages, the progress of a load and the graphics card. See [Status bar](#status). |

![The Slices tab: the menu bar, the tab strip, the slice image, the side panel and the status bar, each with a number](img/01/window-slice.jpg)

*The **Slices** tab with five numbered parts. The **Dataset** section (4) is closed on this tab.*

| No. | Part | Function |
|---|---|---|
| 1 | Menu bar | The same menus as on the other tabs. |
| 2 | Tab strip | Switches between the tabs. |
| 3 | Slice image | One slice of the volume. See [Slices](05-slice-view.md). |
| 4 | Side panel | The sections **Dataset**, **Slice view** and **Measure**. The panel is wider than on the other tab (860 pixels at first). |
| 5 | Status bar | The same status bar as on the other tabs. |

The third tab, **Analysis**, has six numbered steps in its side panel. See [Analysis](09-analysis.md).

<a id="first-start"></a>
## The first start

**In short:** At the first start on a computer, RVox looks at the computer and offers settings that fit it. Nothing changes until you click.

**Details**

The window **Set up RVox for this computer** opens. RVox looks at the graphics card, the memory, the processor and the drive. Then it measures them for a few seconds. **Cancel** stops the measurement.

1. Read the table. It shows the offered value, your value now and the reason.
2. Click **Use these settings** to take all of them, or **Keep my settings** to change nothing.
3. Open a dataset.

On a new installation, the values of **Load options** come from the computer from the start. A computer with a large graphics card loads larger scans at full resolution.

If you used an older version of RVox, you see the offer one time. Your settings stay until you click **Use these settings**.

You can open the window again with **Tools** > **System check...**. All controls and the rules are in [System check](07-menus-and-tools.md#system).

## Open a dataset

**In short:** Open a folder of slice files, one slice file, or one volume file. You can use a menu, drag and drop, the recent list or the command line.

**Details**

A *dataset* is the folder of slice files that a scanner wrote, or one volume file. RVox reads these files:

- Slice files: BMP, TIFF, PNG and JPEG files with a number at the end of the name, for example `name_rec00000380.bmp`. A stack needs at least 2 files.
- Volume files: NRRD (`.nrrd`, `.nhdr`), MetaImage (`.mhd`, `.mha`) and raw files (`.raw`, `.vol`). A TIFF file with more than one page also counts as a volume file.
- Viewing projects: a `.rvox.json` file that you saved with **File** > **Save project...**.

For a movie or a view of one dataset, use **File** > **Save project...**. It saves the view and movie settings in one `.rvox.json` file. For a study with several scans, groups, classifiers and counts, use **Project** > **New project...**. It makes an analysis project folder with the extension .rvoxproj. Neither format copies the scan data or keeps the temporary measurement list. Export measurements to CSV before closing or changing the loaded volume. See [Viewing projects](07-menus-and-tools.md#menu.file.save-project) and [Analysis projects](09-analysis.md#project).

The program does these things when it looks at a folder:

- It sorts the slice files by the number at the end of the name.
- It ignores the side images of a scanner (names that end in `_spr`, `_arc` or `_pp`).
- It reads the scanner log file in the folder, when there is one. The log gives the pixel size and the scan settings.
- It uses the stack with the most files when the folder holds more than one stack. When you pick one slice file, the stack of that file comes first.

NOTE: A raw file needs its size in the file name, for example `name_512x512x300_u16.raw`. Without it the program shows an error. The program reads 8-bit and 16-bit unsigned data only.

| Way to open | What you do |
|---|---|
| Folder | Select **File** > **Open folder...** or press `Ctrl` + `O`. Windows shows a folder window. Select the dataset folder and confirm. |
| File | Select **File** > **Open file...**. Windows shows a file window. Select one slice file or one volume file. |
| Recent list | Select **File** > **Open recent**, then a path. The program keeps the last 20 datasets. The welcome screen shows the last 8. |
| Drag and drop | Drag a folder, a file or a project from Windows onto the window. See [Drop to open](02-3d-view.md#viewport.drop). |
| Command line | Start the program with the path: `rvox "D:\scans\sample"`. The path can be a folder, a slice file, a volume file or a project. |

![The welcome screen with the Open folder button and the text Drop a dataset folder, slice file or project here](img/01/welcome.png)

*The welcome screen before you open a dataset. The list of recent datasets appears under the button when the program has one.*

| No. | Control | Function |
|---|---|---|
| 1 | **Open folder...** | Opens the same folder window as **File** > **Open folder...**. |

To open a dataset from the menu:

1. Select **File** > **Open folder...**.
2. Select the dataset folder in the window that Windows shows.
3. Confirm the folder.
4. Look at the status bar. The program shows a progress bar and a message.

The program draws a coarse picture of the volume first. Then it draws the full picture. See the next section.

CAUTION: A new dataset replaces the loaded volume. The program drops all measurements of the old volume and shows a yellow message.

## What happens while a dataset loads

**In short:** The program shows a coarse preview in a fraction of a second. It then loads the full volume and replaces the preview. You can work with the preview, and you can cancel the load.

**Details**

A load has these stages:

1. The status bar shows **Opening ...** and the path. The program looks at the files.
2. The message changes to **Loading** and the name, the size and the decimation step. The text **(from cache)** appears when the cache has the volume.
3. The program reads a few slices and builds the preview. The 3D view shows the preview. A yellow text in the top left corner says **Preview (low resolution) - full data loading ...**.
4. The status bar shows the progress bar **Loading full resolution** with a percentage and a **Cancel** button.
5. The program replaces the preview with the full volume. The yellow text changes to **Sending full resolution to the graphics card ...** and a percentage. The window stays usable.
6. The message **Loaded** shows the load time. The **Dataset** section lists the load statistics.

When the cache has the volume, the program skips the preview and shows the full volume at once. A cached load of the example dataset takes 0.04 seconds.

![Two 3D views of the same specimen: the preview on the left and the full volume at decimation 1/8 on the right](img/01/preview-before-after.jpg)

*Before: the preview (192 x 192 x 84 voxels). After: the full volume (504 x 504 x 220 voxels) at decimation 1/8.*

![The status bar during a load: Loading full resolution with a progress bar, the Cancel button and a message](img/01/status-loading.png)

*The status bar during a load.*

| No. | Part | Function |
|---|---|---|
| 1 | Progress label | Names the stage: **Loading** or **Loading full resolution**. |
| 2 | **Cancel** | Stops the load. You can also press `Esc` when no tool is on. |
| 3 | Message | Tells what the program did last, for example **Preview ready in 33 ms; loading full resolution ...**. |
| 4 | Load statistics | Shows the time to the preview. |

Observe these rules during a preview:

- The measuring tools of the **Slices** tab are off. The **Measure** section shows the message **Measuring is off: full resolution is still loading.**
- You can turn, move and zoom the 3D view, and you can change the render settings.
- A second load cancels the first load.

NOTE: A volume file (NRRD, MetaImage, raw or multi-page TIFF) has no preview and no cache. The program reads the whole file first. Then it applies the region of interest and the decimation.

**After a cancel.** The program keeps the preview. The overlay of the 3D view says **Preview only (low resolution) - loading stopped. Open the dataset again for full resolution.** The row **State** of the **Dataset** section says **low-resolution preview only; loading stopped**. The measuring tools stay off. The **Measure** section says **Measuring is off: only the preview is loaded. Open the dataset again for full resolution.** The status bar says **Loading cancelled.**

NOTE: To get the full volume after a cancel, open the dataset again.

<a id="dataset"></a>
## Dataset section

**In short:** The **Dataset** section lists the facts about the loaded volume: size, voxel size, memory, decimation and the load statistics. It changes no setting.

**Details**

The section is at the top of the side panel on the tabs **3D view** and **Slices**. It starts open on the **3D view** tab and closed on the **Slices** tab. It is empty (**No dataset loaded.**) until you open a dataset. The section shows the name and the size. The other rows are under **Advanced**. The rows that the program shows depend on the data.

![The Dataset section with the fold Advanced open and six numbered parts](img/01/dataset.png)

*The **Dataset** section of the built-in phantom, with **Advanced** open.*

| No. | Rows | Function |
|---|---|---|
| 1 | **Name** | The name of the stack (the file name without the number) or the volume file. |
| 2 | **Dimensions** | See the table below. |
| 3 | **Voxel size** | See the table below. |
| 4 | **Physical size** | The edge lengths of the volume, for example 14.279 mm x 14.279 mm x 6.219 mm. |
| 5 | <a id="load.line"></a>**Load options...** | The line before the button says at which resolution the volume is loaded. The button opens the window [Load options](#load). |
| 6 | **Advanced** | Shows the other rows. |

These rows are under **Advanced**:

- **Memory** and **Decimation**: see the table below.
- **Source**: the size of the dataset on disk.
- **Pixel size**, **Scanner**, **Source voltage**, **Source current**, **Filter**, **Slices**: facts from the scanner log file and the number of slice files. The rows are only present when the log has the values.
- **Load time**, **Throughput**, **Files read**, **Threads**, **Decimation step**, **Cache**: the statistics of the last load.

| Row | What it shows |
|---|---|
| <a id="dataset.dimensions"></a>**Dimensions** | The number of voxels in X, Y and Z of the loaded volume. The example is 2016 x 2016 x 878 voxels. |
| <a id="dataset.voxel-size"></a>**Voxel size** | The edge length of one voxel, in nm, µm or mm. The example is 7.08 µm. The text **(assumed)** follows the value when the data has no voxel size. Then the program uses 1 µm. When the three edges differ, the program shows three values. |
| <a id="dataset.memory"></a>**Memory** | The memory that the volume uses on your computer. The example uses 3.32 GB. |
| <a id="dataset.decimation"></a>**Decimation** | **none** when the program loaded every voxel. **1/2** means that the volume has half the voxels on each axis. See [Decimation](#load.decimation). |

The other rows:

| Row | What it shows |
|---|---|
| **Bit depth** | 8-bit or 16-bit. The program does not change it. |
| **ROI** | The region of interest in source voxels. The row appears only when you loaded a region. |
| **Preview** | **yes (low resolution)** while the preview is on the screen. The **State** row tells you if the full data is loading or if loading stopped. |
| **State**, **Time to preview** | Appear while the preview is on the screen. **State** says **low-resolution preview; full data is loading** while the load runs, and **low-resolution preview only; loading stopped** after a cancel. The time is in milliseconds. |
| **Load time** | The seconds that the load took. |
| **Throughput** | The megabytes per second that the program read. The text **from cache** replaces it when the cache had the volume. |
| **Files read** | The number of files and their size in MB. It is 0 for a cached load. |
| **Threads** | The number of reading threads. It is 0 for a cached load. |
| **Decimation step** | The step that the program used, as a number. |
| **Cache** | **hit** when the cache had the volume. **miss** when the program read the files. |

NOTE: The voxel size of a decimated volume is the pixel size of the scanner multiplied by the decimation step. The example has a pixel size of 3.54 µm and a step of 2. The voxel size is 7.08 µm.

<a id="load"></a>
## Load options

**In short:** The window **Load options** sets how the program reads the next dataset. It sets how much the program shrinks the data, how fast it reads and which part it loads. The loaded volume changes only when you load again.

**Details**

Open the window with **File** > **Load options...**, or with the button **Load options...** in the **Dataset** section. Then do one of these steps:

- Click **Open folder...** or **Open file...** in the window to open a dataset with the new options.
- Click **Reload with these options** to load the open dataset again.

The program saves your load options for the next start. It uses them for each dataset that you open.

<a id="load-limits"></a>**Limits.** Each number has limits that come from your computer:

- **Recommended range.** The control shows no message.
- **Above the recommended range.** You can use the value. A line with a warning sign says what happens, for example "This needs 34.6 GB of card memory; 30.0 GB is free."
- **More than the computer can hold.** The control stops there, and a line says why.

The program does not change a value that you saved before, also when it is above a limit. It then loads with the highest value that fits.

![The window Load options with ten numbered controls](img/01/load-options.png)

*The window **Load options**. The values depend on your computer.*

| No. | Control | Function |
|---|---|---|
| 1 | **Decimation** | The shrink factor on every axis. See [Decimation](#load.decimation). |
| 2 | **Quality** | **Fast** or **Best**. See [Quality](#load.quality). |
| 3 | **Memory budget** | The largest volume that automatic decimation allows. See [Memory budget](#load.memory). |
| 4 | **Max dimension** | The longest edge that automatic decimation allows. See [Max dimension](#load.max-dim). |
| 5 | **Threads** | The number of reading threads. See [Threads](#load.threads). |
| 6 | **Preview**, **Cache** | Two check boxes. See [Preview](#load.preview) and [Cache](#load.cache). |
| 7 | **Preview size** | The size of the preview. See [Preview size](#load.preview-size). |
| 8 | **Region of interest** | Loads only a box of the dataset. See [Region of interest](#load.roi). |
| 9 | Table of the steps | Shows what each step needs, and whether it fits. See [Result of a load](#load.outcome). |
| 10 | **Reload with these options** | Loads the dataset again. See [Reload](#load.reload). |

<a id="load.recommended"></a>**Use the recommended values** takes all load options from the [System check](07-menus-and-tools.md#system). It does not change the region of interest.

### Decimation

<a id="load.decimation"></a>
**In short:** Decimation makes the volume smaller by loading only a part of the voxels. A large step loads fast and uses little memory, but the volume has less detail.

**Details**

A step of 2 combines 2 x 2 voxels of a slice into one voxel and keeps every second slice. This halves the number of voxels on each axis. The volume has one eighth of the voxels. The voxel size doubles.

The list has these entries: **Auto**, **1 (full)**, **1/2**, **1/3**, **1/4**, **1/6** and **1/8**.

![The decimation list with the entries Auto, 1 (full), 1/2, 1/3, 1/4, 1/6 and 1/8](img/01/decimation-list.png)

*The open **Decimation** list.*

| Entry | Result |
|---|---|
| <a id="load.decimation.auto"></a>**Auto** | The program uses the smallest step that fits the memory budget and the maximum dimension. The graphics card can lower the maximum dimension. The example dataset (4032 x 4032 x 1755 voxels, 8 bit) needs 26.6 GB at full resolution. It gets step 1 with a budget of 27 GB or more, and step 2 with 4 GB. |
| **1 (full)** | Every voxel. |
| **1/2** to **1/8** | A fixed step. The program uses it, whatever the memory budget is. |

A step that your computer cannot hold is grey. Keep the pointer on it to read the reason. When no dataset is open, the program does not know the size. It then stops a load that needs more memory than the computer has, and tells you the step to use.

![Two 3D views of the same specimen: decimation 1/2 on the left and decimation 1/8 on the right](img/01/decimation-before-after.jpg)

*Before: decimation 1/2. After: decimation 1/8. The camera is the same. The right picture has less noise and less detail.*

To change the decimation:

1. Click **Load options...** in the **Dataset** section.
2. Select an entry in the **Decimation** list.
3. Click **Reload with these options**.
4. Look at **Dimensions** in the **Dataset** section. The size has changed.

NOTE: The table of the steps shows the size and the memory before you reload.

CAUTION: A new decimation loads a different volume. The program drops the measurements of the old volume.

### Quality

<a id="load.quality"></a>
**In short:** **Fast** is quick. **Best** is slower and gives a smoother volume. Quality has an effect only when the decimation step is larger than 1.

**Details**

**Fast** reads only every n-th slice file (n is the step) and averages the voxels in X and Y. **Best** reads all slice files and averages the voxels in X, Y and Z. **Best** reads n times more files than **Fast**, so it is slower. A volume file ignores this setting.

NOTE: The cache keeps a separate volume for each quality.

### Memory budget

<a id="load.memory"></a>
**In short:** The memory budget is the largest volume that **Auto** decimation loads. The recommended value depends on your computer.

**Details**

The text beside the control shows the recommended value and the highest value. The highest value is the smaller one of these sizes:

- The memory of the graphics card without 5 percent and 0.5 GB. The window and the driver need that part.
- The memory of the computer without a tenth of it (2 GB to 16 GB). For integrated graphics it is half of that, because the volume is in the memory twice.
- Less than 4 GB with DirectX 12, because DirectX 12 takes no larger volume in one piece.

A fixed step ignores the budget. The table of the steps shows what it needs.

### Max dimension

<a id="load.max-dim"></a>
**In short:** The maximum dimension is the longest edge that **Auto** decimation allows. The recommended value is the limit of the graphics card.

**Details**

The range is 64 voxels to the longest edge that the graphics card can hold. That is 16384 voxels for many cards with Vulkan and 2048 voxels with DirectX 12. When you type a larger value, the control stops at the limit. A fixed step with a longer edge is grey.

NOTE: If the graphics card refuses a volume, use a larger decimation step or **Auto**. Other programs can use the memory of the card too.

### Threads

<a id="load.threads"></a>
**In short:** Threads sets how many workers read and decode files at the same time. **auto** is the best choice.

**Details**

The highest value is four times the number of threads of the processor, but not more than 256. A line appears when you select more threads than the processor has. The program shows the value 0 as **auto**. It then uses all threads of the processor, but not more than 12. The **Dataset** section shows the number that the last load used.

### Preview and Preview size

<a id="load.preview"></a>
**In short:** **Preview** shows a coarse volume first. The full volume replaces it when it is ready.

**Details**

Keep **Preview** on for a large dataset on a slow disk. The preview appears in a fraction of a second. Switch it off to skip the extra pass.

<a id="load.preview-size"></a>
**Preview size** is the longest edge of the preview in voxels. The range is 32 to 1024 voxels. The recommended value is 128, 192 or 256, for your processor and graphics. The control is only visible when **Preview** is on. The preview step is the larger one of two values: the step for this size and the step of the full volume. The example preview has 192 x 192 x 84 voxels (decimation 1/21).

### Cache

<a id="load.cache"></a>
**In short:** **Cache** keeps the loaded volume on disk. A later load of the same data is much faster.

**Details**

With **Cache** on, the program writes the volume to the cache after you have it. It reads the volume from the cache the next time. The program makes a new cache entry when one of these things changes: the folder, the files, the decimation step, the quality or the region.

- The cache folder is `%LOCALAPPDATA%\rvox\cache`.
- The cache has a limit. It is 50 GB without the system check. The [System check](07-menus-and-tools.md#system) offers a size for the drive, and another folder. The program removes the oldest entries first.
- **Tools** > **Clear volume cache** deletes all entries after you confirm. See [Menus and tools](07-menus-and-tools.md).

The example dataset needs 0.04 seconds from the cache.

### Region of interest

<a id="load.roi"></a>
**In short:** **Region of interest** loads only a box of the dataset. This saves time and memory when you need a small part.

**Details**

Select the check box. The three ranges appear. They show the whole dataset. All numbers are voxels of the source dataset, not voxels of the decimated volume.

![The window Load options with a region of interest set](img/01/roi-fields.png)

*The region at first: the whole dataset.*

| No. | Control | Function |
|---|---|---|
| 1 | **Region of interest** | Switches the region on or off. |
| 2 | <a id="load.roi.z"></a>**Z (slices)** | The first slice (included) and the end slice (not included). |
| 3 | <a id="load.roi.x"></a>**X (columns)** | The first column (included) and the end column (not included). |
| 4 | <a id="load.roi.y"></a>**Y (rows)** | The first row (included) and the end row (not included). |
| 5 | <a id="load.roi.reset"></a>**Reset ROI** | Sets the region to the whole dataset. |
| 6 | Table of the steps | Shows the size and the memory for the region. |
| 7 | **Reload with these options** | Loads the region. |

To load a region:

1. Select **Region of interest**.
2. Click a number, type a new value and press `Enter`. Set the end values first.
3. Check the table of the steps.
4. Click **Reload with these options**.

The program makes sure that each range holds at least one voxel. It swaps a first value that is larger than the end value.

![Two 3D views: the whole dataset on the left and the region of interest on the right, both at decimation 1/4](img/01/roi-before-after.jpg)

*Before: the whole dataset at 1/4. After: the region of interest at 1/4. The scale bar changes from 5 mm to 2 mm, because the picture shows less of the dataset.*

CAUTION: A region loads a different volume. The program drops the measurements of the old volume.

### Result of a load

<a id="load.outcome"></a>
**In short:** The table shows what each decimation step needs, before you load. It says which steps fit, and which step **Auto** takes and why.

**Details**

![The window Load options on a small laptop: the table of the steps, step 1 does not fit](img/01/load-limits.png)

*A scan of 3712 x 3712 x 2511 voxels on a laptop with 6 GB of card memory and 16 GB of memory. Full resolution does not fit. **Auto** takes 1/3.*

| Column | What it shows |
|---|---|
| **Step** | The decimation step. Click a step to select it. The step in use is marked. |
| **Voxels** | The size of the loaded volume. |
| **Memory** | The main memory for the load, with the buffers of the reading threads. |
| **Card** | The memory of the graphics card for the volume. |
| Last column | **fits**, **tight** (above the recommended range or above the free memory) or **does not fit**. **(Auto)** marks the step that **Auto** takes. |

The line below the table says why **Auto** takes its step. The table is only visible when a dataset is open.

### Reload

<a id="load.reload"></a>
**In short:** **Reload with these options** loads the open dataset again with the options above it.

**Details**

The button is off until you open a dataset. A reload keeps your camera, your intensity window and your transfer function. It cancels a load that is still running. Use it after each change of the load options.

<a id="tabs"></a>
## The three tabs

**In short:** The tab **3D view** shows the volume in 3D. The tab **Slices** shows flat slices and has the measuring tools. The tab **Analysis** trains a classifier, counts objects and compares groups.

**Details**

The tab strip is above the picture. All three tabs are always there. The active tab is lighter and has a blue line. The "i" button at the right end of the strip opens the manual for the active tab.

![The tab strip with the three tabs and the i button](img/01/tabs.png)

*The tab strip.*

| No. | Control | Function |
|---|---|---|
| 1 | <a id="tabs.3d"></a>**3D view** | Shows the volume in 3D. Shortcut: `Ctrl` + `1`. See [The 3D view](02-3d-view.md). |
| 2 | <a id="tabs.slice"></a>**Slices** | Shows slices and the measuring tools. Shortcut: `Ctrl` + `2`. See [Slices](05-slice-view.md) and [Measure](06-measure.md). |
| 3 | <a id="tabs.analysis"></a>**Analysis** | Shows the steps of an analysis. Shortcut: `Ctrl` + `3`. See [Analysis](09-analysis.md). |
| 4 | "i" button | Opens the manual at the topic of the active tab. |

All tabs share the loaded volume, the intensity window and the colours. Each tab has its own side panel:

| Tab | Side panel |
|---|---|
| **3D view** | **Look**: **Dataset**, **Render**, **Colours**, **Clipping**, **Camera**. **Tools**: **Measure**, **Crop region**, **Movie**. |
| **Slices** | **Look**: **Dataset**, **Slice view**. **Tools**: **Measure**. |
| **Analysis** | The project line, the steps **1 Mask** to **6 Compare**, and **All scans**. |

NOTE: You can also switch the tab with the items **3D view**, **Slices** and **Analysis** of the **View** menu.

<a id="layout"></a>
## The side panel

**In short:** The side panel holds the controls in sections. Click a coloured bar to open or fold a section. The controls that you need less often are under **Advanced**.

**Details**

| Part | Function |
|---|---|
| <a id="layout.look"></a>**Look** | The heading of the sections that change how the data looks. A thin bar of one colour is at the left of these sections. |
| <a id="layout.tools"></a>**Tools** | The heading of the sections with tools for the mouse and with the movie. Their bar has another colour. |
| Section | A coloured bar with a name and an "i" button. The controls below it have the same colour, but darker. |
| <a id="layout.advanced"></a>**Advanced** | More controls of the section. Click the word to show or hide them. They are hidden at first. The program remembers which of them you opened, also after a new start. |

At each start of the program, the sections **Dataset**, **Render** and **Colours** are open on the **3D view** tab.

**The colours.** Each section has its own colour, so that you find it again quickly. You can choose other colours with **View** > [Palette](07-menus-and-tools.md#menu.view.palette). One yellow is only for warnings. A warning always has a sign (a triangle) and a text.

<a id="status"></a>
## Status bar

**In short:** The status bar at the bottom of the window shows the latest message, the progress of a load and the graphics card.

**Details**

![The status bar with the message, the load statistics and the graphics card](img/01/status.png)

*The status bar after a load.*

| No. | Part | Function |
|---|---|---|
| 1 | <a id="status.message"></a>Message | The latest message. White is information. A warning is yellow and an error is red, and both have a sign (a triangle). The program cuts a long message. |
| 2 | <a id="status.stats"></a>Load statistics | The time and the speed of the last load, for example **total 0.03 s, from cache, decimated 1/2**. During a load it shows **preview in 33 ms**. |
| 3 | <a id="status.gpu"></a>GPU | The graphics card and the graphics interface (Vulkan or DirectX 12). **GPU: none** in red means that no graphics card is usable. |

<a id="status.tool"></a>
**The active tool.** While a tool has the mouse, the status bar shows its name at the left end, for example **Magic wand on · Esc to stop**. It has the colour of the section of the tool. Click it, or press `Esc`, to stop the tool. See [Tools and the mouse](02-3d-view.md#tools-and-the-mouse).

The bar shows more rows while the program works:

| Row | When | Function |
|---|---|---|
| **Loading** or **Loading full resolution** | During a load | A progress bar with a percentage. A bar without a percentage means that the size is not known yet. |
| **Exporting frame n/m** | During a movie export | A progress bar and **Cancel export**. |
| A label with a progress bar | During a volume export | A progress bar and **Cancel**. |
| <a id="status.cancel"></a>**Cancel** | During a load or an export | Stops the work. During a load, `Esc` does the same when no tool is on. |

Before you open a dataset the bar shows **Ready. Drop a dataset folder or file onto the window to open it.**

NOTE: The program writes each message to a log file too. **Tools** > **Show log** opens the log.

<a id="dialog"></a>
## Error messages

**In short:** When something fails, the program opens a window with the title **Something went wrong** and the reason. It also writes the message in the status bar in red.

**Details**

![The window Something went wrong with the buttons OK, Copy message and Open log folder](img/01/error-dialog.png)

*The error window. The example message says that the folder has no slice stack.*

| No. | Control | Function |
|---|---|---|
| 1 | <a id="dialog.error.ok"></a>**OK** | Closes the window. |
| 2 | <a id="dialog.error.copy"></a>**Copy message** | Copies the message text to the clipboard. Paste it into a message to support. |
| 3 | <a id="dialog.error.log-folder"></a>**Open log folder** | Opens the folder with the log files in Windows. |

The messages that you see most often:

| Message starts with | Meaning and action |
|---|---|
| **Could not open the dataset: not found: no slice stack found in ...** | The folder has no numbered image files, or only one. Select the folder that holds the slice files. |
| **Could not open the dataset: ... does not exist** | The path is wrong or the drive is not available. |
| **Loading failed: ... The low-resolution preview is still shown.** | The full load failed after the preview. Check the disk, then reload. |
| **The volume could not be shown: ...** | The graphics card refused the volume, often because it is too large. Use a larger decimation step. |
| **Rendering failed: ...** | The graphics card failed to draw. Open **Tools** > **Diagnostics...** and send the report to support. |
| **No GPU backend is available ...** | The program found no usable graphics card. Install a driver for Vulkan or DirectX 12. |

NOTE: A yellow warning, for example **Only a software graphics adapter is available**, does not open a window. It appears in the status bar only.

## Tooltips and the "i" button

**In short:** Rest the pointer on a control for half a second and a tooltip appears. The "i" button next to a section title opens this manual at the topic of the section.

**Details**

A tooltip has up to three lines. It opens outside the panel that holds the control, so it does not hide the controls around it. For the side panel it opens on the left of the panel. For the status bar it opens above the bar. For the menu bar and the tab strip it opens below.

![A tooltip for the Mode control, shown next to the side panel](img/01/tooltip.png)

*The tooltip of **Mode**. The text is: "Composite shows opacity and colour. MIP shows the brightest voxel on each ray."*

The round "i" button is at the right end of each section header, of the tab strip and of some windows. Click it. The program opens the manual in your web browser at the topic of that section or tab. **Help** > **User manual** opens the first page of the manual.

<a id="manual-search"></a>
### Search the manual

**In short:** The manual page has a search field at the top left. Type one or more words. The page shows the sections that have all the words.

**Details**

1. Click the **Search the manual** field, or press `/`. `Ctrl` + `K` does the same.
2. Type one or more words, for example `tolerance` or `movie quality`. Capital letters make no difference. A part of a word is sufficient: `smooth` also finds "smoothing".
3. The list of chapters changes into a list of results. Each result is one section: its title, its chapter and a line of its text. Sections with the words in the title come first. A maximum of 40 results show.
4. Click a result, or select it with the arrow keys and press `Enter`. The page goes to the section and marks the words in yellow.
5. To see the list of chapters again, click **x** in the field or press `Esc`.

NOTE: The search is in the manual page `index.html` only. That is the page that the "i" buttons open. It does not use the internet. If you read the chapters as separate files, for example on the website of the project, use the search of your web browser (`Ctrl` + `F`).

## See also

- [The 3D view](02-3d-view.md) for the mouse, **Render**, **Clipping**, **Crop region** and **Camera**.
- [Colours](03-transfer-function.md) for colours and opacity.
- [Slices](05-slice-view.md) and [Measure](06-measure.md) for the **Slices** tab.
- [Analysis](09-analysis.md) for the **Analysis** tab.
- [Menus and tools](07-menus-and-tools.md) for the menus, the cache and the log.
- [Tutorials](08-tutorials.md) for complete examples.
