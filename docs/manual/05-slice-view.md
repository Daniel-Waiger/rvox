# Slices

This chapter describes the **Slices** tab. The tab shows flat slices of the volume. You set the plane, the slice and the look of the slice image, and you can show three planes together with **Ortho**. The tools that measure on the slices are in [chapter 6](06-measure.md).

In this chapter:

- [The Slices tab at a glance](#slice) - [Planes](#planes) - [Slice number](#slice-number) - [Moving through the slices](#moving) - [Zoom, pan and fit](#zoom) - [Scale bar and value read-out](#readout) - [Intensity window and Auto](#window) - [The colours of the 3D view](#colours) - [Ortho](#ortho) - [See also](#see-also)

All pictures in this chapter show the same dataset: 2016 x 2016 x 878 voxels, 7.08 µm per voxel. The program loaded it with decimation 1/2 from a scan of 4032 x 4032 x 1755 voxels.

<a id="slice"></a>
<a id="viewer"></a>
## The Slices tab at a glance

**In short:** The **Slices** tab shows one slice of the volume as a picture. The **Slice view** section of the side panel sets which slice you see and how it looks. The **Measure** section is below it.

**Details**

Click the **Slices** tab at the top of the window, or press `Ctrl` + `2`. Press `Ctrl` + `1` to go back to the **3D view** tab. If no dataset is open, the side panel shows "Open a dataset to see its slices." See [Get started](01-get-started.md) for how to load a dataset.

The window has three parts:

- The slice image fills the left side.
- The **Slice view** section, in the group **Look**, sets the plane, the slice, the intensity window and the colours.
- The **Measure** section, in the group **Tools**, holds the measuring tools and the list of measurements.

On this tab the **Dataset** section is closed at the start. The **Slice view** and **Measure** sections are then at the top of the side panel. The side panel is 860 pixels wide at the start, so the whole table of measurements is in view. Click the **Dataset** header to open the section.

![The Slices tab with numbered pointers on the slice tag, the slice image, the scale bar and the two sections](img/05/layout.png)

*The **Slices** tab with the built-in phantom.*

| No. | Control | Function |
|---|---|---|
| 1 | Slice tag | Shows the plane and the slice number, for example `XY  slice 300 / 877`. |
| 2 | Slice image | Shows the slice. The measuring tools draw here. |
| 3 | Scale bar | Shows a length in µm or mm. It follows the zoom. |
| 4 | **Slice view** section | Sets the plane, the slice, the window and the colours. |
| 5 | **Measure** section | Holds the measuring tools and the list. See [Measure](06-measure.md). |

The **Slice view** section has these controls:

![The Slice view section with eight numbered pointers](img/05/section.png)

*The **Slice view** section with **Advanced** open.*

| No. | Control | Function |
|---|---|---|
| 1 | **XY**, **XZ**, **YZ**, **Ortho** | Choose the plane, or the three planes together. |
| 2 | Slice slider and number box | Set the slice. |
| 3 | `/ 95` | The number of the last slice. |
| 4 | **Window** | The lower and upper intensity that show as black and white. |
| 5 | **Auto** | Sets the window from the data. |
| 6 | **Fit image to view** | Fits the slice image to the view. |
| 7 | **Advanced** | Shows the controls below it. |
| 8 | **Use the colours of the 3D view**, **Crosshair** | Colour the slice with the transfer function. Show or hide the lines in **Ortho**. |

When the data is decimated or cropped, one more line shows the slice number in the source dataset.

<a id="planes"></a>
## Planes

**In short:** A plane is the direction of a slice. **XY** shows the slices as the scanner made them. **XZ** and **YZ** cut the volume the other way.

**Details**

Click **XY**, **XZ** or **YZ** in the **Slice view** section. The program remembers the slice number of each plane.

<a id="slice.plane.xy"></a>
<a id="slice.plane.xz"></a>
<a id="slice.plane.yz"></a>

| Button | The slice image shows | Right in the picture | Down in the picture | Number of slices |
|---|---|---|---|---|
| **XY** | A slice across the Z axis. These are the original slice files. | X | Y | The size in Z (878 here) |
| **XZ** | A slice across the Y axis. | X | Z | The size in Y (2016 here) |
| **YZ** | A slice across the X axis. | Y | Z | The size in X (2016 here) |

In **XZ** and **YZ**, slice 0 of Z is at the top of the picture. The volume has the same voxel size in all directions in this dataset, so the pictures show the true shape.

![The XZ plane at slice 1010 and the YZ plane at slice 1010, side by side](img/05/planes.png)

*The XZ plane (left) and the YZ plane (right) of the same dataset. In both, the Z axis points down.*

NOTE: If the voxels are not cubic, the program scales the picture with the true size of each voxel. Lengths you measure use the same sizes.

<a id="slice-number"></a>
## Slice number

**In short:** The slice number starts at 0, like the slice files. The program shows `slice 300 / 877`: the slice you see, and the last slice.

**Details**

Slice 0 is the first slice. In a plane with 878 slices, the last slice is 877. The number of the last slice is always the number of slices minus 1.

<a id="slice.index"></a>
<a id="slice.last"></a>
<a id="slice.source"></a>

| Control | What it shows or does |
|---|---|
| **Slice** (slider and number box) | the slice of the plane you see. Drag the slider, or click the number box and type a number. |
| `/ 877` | the number of the last slice of this plane. |
| Source dataset slice | the slice number in the full-resolution source dataset. |

The source dataset slice shows only when the program loaded the data with decimation or with a region of interest. Example: decimation 1/2 gives the text "Source dataset slice 601 (loaded slice 300)". One loaded slice covers two source slices. The program shows the source slice at the centre of the loaded slice. With decimation 1/2, the source slice is 2 x loaded slice + 1. In **Ortho**, the text `(source 571)` follows each slider.

<a id="moving"></a>
## Moving through the slices

**In short:** Turn the mouse wheel or press an arrow key to go to the next or the previous slice.

**Details**

<a id="viewer.navigate"></a>

| Action | Result |
|---|---|
| One notch of the wheel towards you, or `Down`, `Right`, `PageDown` | Next slice. |
| One notch of the wheel away from you, or `Up`, `Left`, `PageUp` | Previous slice. |
| Drag the slider | Go to any slice. |

The pointer must be on the slice image. One notch of the wheel moves one slice. A wheel with fine steps sends parts of a notch. The program adds them up and moves a slice when they make a whole notch. The program does not go past slice 0 or the last slice. In **Ortho**, the key and the wheel change the slice of the pane under the pointer.

![Slice 300 and slice 330 of the XY plane, before and after 30 wheel steps](img/05/step.png)

*Thirty wheel steps towards you change the slice from 300 to 330.*

<a id="zoom"></a>
## Zoom, pan and fit

**In short:** `Ctrl` + wheel zooms at the pointer. Drag to move the picture. **Fit image to view** shows the whole slice again.

**Details**

| Action | Result |
|---|---|
| `Ctrl` + wheel (or a pinch gesture) | Zoom in or out at the pointer. |
| Left drag, when no tool is on | Move the picture. In **Ortho** a left drag moves the crosshair. |
| Middle or right drag | Move the picture, also when a tool is on. |
| Hold `Space` + left drag, when a tool is on | Move the picture. The tool stays on. See [Tools and the mouse](02-3d-view.md#tools-and-the-mouse). |
| Double-click with the **Pointer** tool | Fit the slice to the view. |
| **Fit image to view** (**Fit images to views** in **Ortho**) | Fit the slice to the view. |

The program keeps part of the image in the view when you pan. The program fits the slice again when the size of the slice image changes. This happens when you change to a plane of another size, or open another dataset. A new slice of the same plane keeps your zoom.

![The slice before and after a zoom of six wheel steps with the Ctrl key held](img/05/zoom.png)

*Zoom with `Ctrl` + wheel. The scale bar changes from 2 mm to 500 µm.*

![The zoomed slice before and after a middle-button drag](img/05/pan.png)

*A middle-button drag moves the picture.*

![The panned slice before and after a click on Fit image to view](img/05/fit.png)

*A click on **Fit image to view** shows the whole slice.*

<a id="readout"></a>
## Scale bar and value read-out

**In short:** The scale bar shows a length on the slice. The read-out line shows the voxel value and the position under the pointer.

**Details**

The scale bar is at the bottom left of each slice image. It has a length of 1, 2 or 5 times a power of ten (for example 500 µm or 2 mm). It is about 120 screen pixels long. Its label changes when you zoom.

The read-out line is in the **Measure** section, below the tool row. It shows the values under the pointer when the pointer is on the slice image. Outside the image it shows a dash.

<a id="measure.readout"></a>

![The read-out line with three numbered pointers](img/05/readout.png)

*The read-out line, with the pointer on the slice image.*

| No. | Part | Meaning |
|---|---|---|
| 1 | `val 26` | The raw value of the voxel under the pointer. For 8-bit data the range is 0 to 255. |
| 2 | `x 7139.7 y 7639.5 z 2128.5 µm` | The position in micrometres from the corner of the source dataset. |
| 3 | `src 2015.5 2156.6 600.5` | The same position in voxels of the source dataset. |

NOTE: The numbers x, y and z in the read-out are for the three axes of the volume. In an XZ slice, y is the number of the slice.

<a id="window"></a>
## Intensity window and Auto

**In short:** The window sets which voxel values show as black and which show as white. **Auto** chooses a good window from the data. The 3D view uses the same window.

**Details**

The window has two numbers. Values below the lower number show black. Values above the upper number show white. Values between them show as grey, in a straight scale. The numbers are raw voxel values (0 to 255 for 8-bit data).

<a id="slice.window"></a>
<a id="slice.window-auto"></a>

| Control | Function |
|---|---|
| **Window** (two number boxes) | Drag a number, or click it and type. The program applies a typed number when you press `Enter` or click away. The upper number is always at least 1 above the lower one. |
| **Auto** | Sets the window from 0.5 % to 99.9 % of the histogram. |

The text "The window is shared with the 3-D view." reminds you that one change acts on both tabs. See [Render](02-3d-view.md#render.window) for the window in the 3D view.

To use **Auto**:

1. Open the **Slices** tab.
2. Click **Auto**.

The program sets the lower and upper number and redraws the slice. In the example, **Auto** gives 1 to 69.

![The slice with window 0 to 255 and after a click on Auto](img/05/window.png)

*Before: the window is 0 to 255 and the slice is dark. After: **Auto** sets 1 to 69.*

<a id="colours"></a>
## The colours of the 3D view

**In short:** Switch on **Use the colours of the 3D view** (under **Advanced**) to colour the slice with the transfer function. The check box is off at the start. The slice then shows grey.

**Details**

<a id="slice.colours"></a>

With the check box on, each voxel value gets the colour that the transfer function gives for this value. The window still sets the range. Opacity has no effect on the slice. Change the colours in the section **Colours** of the **3D view** tab. See [Colours](03-transfer-function.md).

![The slice in grey and in Hot metal colours](img/05/colours.png)

*Before: grey. After: **Use the colours of the 3D view** is on, with the **Hot metal** preset.*

<a id="slice.fit"></a>
**Fit image to view** is described in [Zoom, pan and fit](#zoom).

<a id="ortho"></a>
## Ortho

**In short:** **Ortho** shows the XY, XZ and YZ planes together. A crosshair in each pane shows where the other two planes cut it. You can measure in each pane.

**Details**

<a id="slice.ortho"></a>
<a id="viewer.ortho"></a>

Click **Ortho** next to **YZ**. The central area shows four cells:

![The Ortho layout with seven numbered pointers](img/05/ortho.png)

*The **Ortho** layout. The window shows the full layout.*

| No. | Control | Function |
|---|---|---|
| 1 | XY pane (blue border) | The XY slice at the z position of the crosshair. |
| 2 | XZ pane (red border) | The XZ slice at the y position. |
| 3 | YZ pane (green border) | The YZ slice at the x position. |
| 4 | Read-out pane | Shows the crosshair voxel, its position and its value. |
| 5 | Three slice sliders | Set the slice of each plane. |
| 6 | **Crosshair** | Shows or hides the crosshair lines. |
| 7 | **Ortho** | Selects this layout. |

The panes have the same scale. If that would make the read-out pane too small, the four cells have equal size. Each pane zooms and pans on its own.

### The crosshair

The crosshair is the point where the three slices meet. Its position is one voxel (x, y, z). The two lines in a pane show the other two planes. The line colour tells which plane it stands for: blue for XY, red for XZ and green for YZ. Example: in the XY pane, the vertical line is green. It marks the YZ plane at this x. The horizontal line is red. It marks the XZ plane at this y. The lines have a small gap around the crosshair point.

### Move the crosshair

With the **Pointer** tool, click or drag in a pane. The two in-plane positions follow the pointer. The slice of the pane you click stays. The other two panes change.

1. Select the **Pointer** tool in the **Measure** section.
2. Press in the XY pane.
3. Drag to a new point.

The program moves the crosshair, and the XZ and YZ panes show new slices.

![The Ortho layout before and after a drag in the XY pane](img/05/crosshair-move.png)

*Before: crosshair at x 1008, y 1078. After the drag: crosshair at x 766, y 725. The XZ and YZ panes show other slices. The XY slice (285) does not change.*

### Slice sliders

<a id="slice.ortho.index"></a>

In **Ortho** the section has three sliders: **XY slice (z)**, **XZ slice (y)** and **YZ slice (x)**. A slider sets one coordinate of the crosshair. The wheel and the arrow keys do the same in the pane under the pointer. Each slider has the number of the last slice and the source slice number.

<a id="slice.crosshair"></a>
### Crosshair check box

Click **Advanced**. Then clear the **Crosshair** check box to hide the lines. The panes stay linked. The check box is on at the start.

![The Ortho layout with the crosshair on and off](img/05/crosshair.png)

*Before: **Crosshair** is on. After: it is off.*

### Read-out pane

The pane shows the crosshair voxel, for example "x 1008 y 1078 z 285". It also shows the position in micrometres, the position in source dataset voxels and the value of the voxel. A one-sentence reminder about the controls follows. When the pane is too small, the program leaves the reminder out and shows the position lines only.

![The read-out pane of the Ortho layout](img/05/ortho-readout.png)

*The read-out pane in a large window. In a small window the reminder is not shown.*

NOTE: In **Ortho**, a shape that you draw in one pane belongs to the slice of that pane. If you start a shape in another pane, the program cancels the unfinished shape. See [Measure](06-measure.md#measure.ortho).

## See also

- [Measure](06-measure.md) - the tools, the list and the labels.
- [3D view](02-3d-view.md) and [Colours](03-transfer-function.md) - the window and the colours.
- [Menus and tools](07-menus-and-tools.md) - the menu entries and the keys.
- [Tutorials](08-tutorials.md).
