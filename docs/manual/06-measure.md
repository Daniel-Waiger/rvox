# Measure

This chapter describes the **Measure** section of the **Slices** tab. You measure lengths, areas and volumes on the slice images, name the structures with labels, and save the numbers as a table. All pictures use the example dataset (voxel size 7.08 µm).

In this chapter:

- [What a measurement is](#measure) - [The tools](#tools) - [Pointer](#measure.tool.pointer) - [Line](#measure.tool.line) - [Freehand](#measure.tool.freehand) - [Polygon](#measure.tool.polygon) - [Magic wand](#measure.tool.wand) - [Smoothing](#measure.smoothing) - [Labels](#labels) - [The list](#list) - [Coordinates](#coordinates) - [By label](#by-label) - [Merge and rename](#merge) - [Measuring in Ortho](#measure.ortho) - [Copy and export](#measure-export) - [When the list clears](#clears) - [Limits](#limits-06) - [See also](#see-also)

<a id="measure"></a>
## What a measurement is

**In short:** A measurement is one shape that you draw on one slice: a line, a freehand line, a polygon or a magic-wand region. The program gives it an id, numbers and a position, and adds it to the list.

**Details**

Each measurement has these parts:

- An **id**. It is a number that starts at 1. It does not change. The program does not use an id again, also after **Clear**.
- A **label** (optional). It is the name of a structure. Many measurements can have the same label.
- A **kind**: Line, Freehand, Polygon or Wand.
- A **slice**: the plane and the slice number where you drew it.
- **Numbers**: length, area, and the mean and the standard deviation of the voxel values.
- A **position**: x, y and z of the anchor point of the shape.

The program measures the raw voxel values of the loaded volume. It uses the true voxel size, also if the voxels are not cubic.

The side panel of the **Slices** tab shows the **Measure** section in the group **Tools**, below the **Slice view** section.

<a id="measure.go"></a>
The **3D view** tab has a **Measure** section too. It shows the number of measurements. Its button **Measure on the slices** goes to the **Slices** tab, because the tools work on flat slices.
This picture shows the label row, the tool row and the options of the magic wand:

![The top of the Measure section with eight numbered pointers](img/06/wand-options.png)

*The top of the **Measure** section, with the **Magic wand** tool selected.*

| No. | Control | Function |
|---|---|---|
| 1 | **Label new measurements as** (text field) | New measurements get this label. See [Labels](#labels). |
| 2 | Drop-down arrow | Lists the labels in use. |
| 3 | **Clear** (small button) | Empties the label field. |
| 4 | Tool row | Selects the tool. |
| 5 | **Tolerance** | Magic wand only. How different a pixel can be. |
| 6 | **Smoothing** | Magic wand only. Averages the noise before the wand compares pixels. |
| 7 | **Diagonal neighbours** | Magic wand only. Lets the region grow across corners. |
| 8 | (i) button | Opens this chapter. |

Under the tool row, a short hint line explains the tool. Below it is the value read-out line. See [Scale bar and value read-out](05-slice-view.md#readout).

![The Measure section before the first measurement](img/06/panel-empty.png)

*The **Measure** section before the first measurement. The list shows "No measurements yet."*

<a id="measure.new-label"></a>
<a id="measure.new-label.pick"></a>
<a id="measure.new-label.clear"></a>
The controls of the label row are described in [Labels](#labels).

<a id="tools"></a>
## The tools

**In short:** The tool row has five tools. **Pointer** selects. **Line**, **Freehand**, **Polygon** and **Magic wand** measure.

**Details**

Click a tool name to select it. The selected tool has a blue background. The tool stays on until you select another tool, press `Esc`, or go to another tab. The status bar shows which tool is on. While you hold `Space`, a left drag moves the picture and the tool rests. See [Tools and the mouse](02-3d-view.md#tools-and-the-mouse). While only the low-resolution preview is loaded, measuring is off and only **Pointer** works.

All measuring tools use the left mouse button. A shape is always drawn on the slice that you see. If you change the slice or the tool while you draw, the program cancels the unfinished shape. The program clamps the points of a shape to the slice image. A shape cannot leave the image.

Every picture pair below shows the slice before and after the measurement.

<a id="measure.tool.pointer"></a>
### Pointer

**In short:** **Pointer** means that no tool is on. `Esc` selects it too. Use it to select a shape, to move around in the slice, or to move the crosshair in **Ortho**.

**Details**

| Action | Result |
|---|---|
| Click on a shape | Selects the measurement. The shape gets a white halo. The list shows the row. |
| Click on empty image | Cancels the selection. |
| Double-click on empty image | Fits the slice to the view. |
| Left drag on empty image | Moves the picture. |
| Middle or right drag | Moves the picture. |
| `Ctrl` + wheel | Zooms. |

You click on the line of a shape. The program accepts a click within 6 screen pixels of the outline. In **Ortho**, a drag on empty image moves the crosshair. See [Ortho](05-slice-view.md#ortho).

<a id="measure.tool.line"></a>
### Line

**In short:** **Line** measures a straight line. Press at the start, drag, and release at the end.

**Details**

1. Select **Line**.
2. Press the left button on the first point.
3. Drag to the second point. The program shows the live length next to the pointer.
4. Release the button.

The program draws the line and adds it to the list. A line that is shorter than 2 screen pixels is not measured.

![The slice before and after a line across a dense structure](img/06/line.png)

*A line across a dense structure. The measurement has the id 1.*

The numbers of a line:

| Number | Definition |
|---|---|
| Length | The distance between the two end points, in µm or mm. The program multiplies the pixel distance by the voxel size. |
| Angle | The angle of the line, in degrees. 0° is to the right. A positive angle turns counter-clockwise on the screen. The range is from -180° to 180°. It is in the status bar and in the CSV file. |
| Mean ± sd | The mean and standard deviation of the raw voxel values on the line. |
| Anchor | The middle of the line. |

The program takes samples on the line. It cuts the line into equal steps of one pixel or less. It reads the voxel at each step point, and at both end points. It does not interpolate. The number of samples (n) is the length in pixels, rounded up, plus 1.

Example: the line in the picture goes from 0.34 to 0.58 of the image width. The length is about 484 pixels, which is 484 x 7.08 µm = 3.43 mm. The program gives 3.427 mm and n=485.

![The status bar text of the line measurement](img/06/line-status.png)

*The status bar shows the result: length, angle, mean ± sd and the number of samples.*

<a id="measure.tool.freehand"></a>
### Freehand

**In short:** **Freehand** measures a curved line that you draw. Press, move the pointer along the structure, and release.

**Details**

1. Select **Freehand**.
2. Press the left button at the start.
3. Move the pointer along the path. The program shows the live length.
4. Release the button.

The program adds the curve to the list. The program adds a point when the pointer has moved 1 screen pixel or more.

![The slice before and after a freehand line](img/06/freehand.png)

*A freehand line across the specimen.*

| Number | Definition |
|---|---|
| Length | The sum of the lengths of all small segments of the path you drew. |
| Mean ± sd | The values of the voxels along the path, taken like on a line, segment by segment. |
| Anchor | The point half way along the path. |

The program simplifies the stored shape after the measurement. This does not change the length. The example gives 6.195 mm and n=904.

![The status bar text of the freehand measurement](img/06/freehand-status.png)

*The result of the freehand measurement.*

<a id="measure.tool.polygon"></a>
### Polygon

**In short:** **Polygon** measures a closed shape with straight sides. Click each corner and close the shape with a double-click.

**Details**

1. Select **Polygon**.
2. Click the first corner.
3. Click each of the next corners. The program draws the sides and shows the live length.
4. Double-click the last corner, or press `Enter`.

The program closes the shape, adds it to the list and shows the result. You can also click on the first corner to close the shape. You need at least 3 corners.

| Key | Result |
|---|---|
| `Backspace` | Removes the last corner. |
| `Esc` | Cancels the shape and switches the tool off. |
| `Enter` | Closes the shape (3 corners or more). |

![The slice before and after an octagon around a dense structure](img/06/polygon.png)

*A polygon with eight corners around a dense structure.*

| Number | Definition |
|---|---|
| Length | The perimeter. It includes the side from the last corner to the first. |
| Area | The area inside the shape. The program uses the shoelace formula and the voxel sizes. |
| Mean ± sd | The values of the voxels whose centre is inside the shape. A centre on the left or top edge counts as inside. A centre on the right or bottom edge counts as outside. |
| Anchor | The centre of area of the polygon. |

Example: a hand calculation from the clicked points gives a perimeter of 4.813 mm and an area of 1.748 mm². The program gives 4.816 mm and 1.749 mm², with n=34874 voxels. The check: 34874 x (7.08 µm)² = 1.748 mm².

CAUTION: If the sides of a polygon cross each other, the area counts parts with opposite turn as negative. Then the area can be different from the number of voxels times the voxel area. Draw polygons without crossing sides.

![The status bar text of the polygon measurement](img/06/polygon-status.png)

*The result of the polygon measurement.*

<a id="measure.tool.wand"></a>
### Magic wand

**In short:** **Magic wand** selects a region with one click. The region has all connected pixels whose value is near the value of the pixel you clicked.

**Details**

1. Select **Magic wand**.
2. Click in the structure.

The program draws the outline of the region and adds the measurement to the list. The pink outline follows the edges of the voxels.

![The slice before and after one click with the magic wand](img/06/wand.png)

*One click in a small structure, with **Tolerance** 20. The pink lines are the edges of the region.*

How the region grows:

1. The seed is the pixel under the pointer. Its value is V. With **Smoothing** 0, V is the raw value. See [Smoothing](#measure.smoothing).
2. A pixel joins the region when its value is from V minus the tolerance to V plus the tolerance.
3. The pixel must touch the region at one of its four sides. With **Diagonal neighbours** on, a touch at a corner is enough.

| Number | Definition |
|---|---|
| Area | The number of voxels in the region, times the voxel area. |
| Length | The perimeter. The program counts every pixel edge between a selected and a non-selected pixel, and every edge on the border of the slice. Holes count too. |
| Mean ± sd | The raw values of all voxels in the region. |
| Anchor | The centre of the selected pixels. |

Example: the region in the picture has 11451 voxels. 11451 x (7.083 µm)² = 574 490 µm², which is the area in the list. Its perimeter is 33.11 mm. That is much more than the perimeter of a smooth shape of this area, because the region has many small holes. **Smoothing** removes such holes. The status bar ends with the hint "The outline is ragged: increase Smoothing".

![The status bar text of the magic wand measurement](img/06/wand-status.png)

*The result of the wand measurement, with **Smoothing** 0.*

#### Tolerance

<a id="measure.tolerance"></a>
**Tolerance** is a raw voxel value. The start value is 16. The range is 0 to 65535. A bigger value gives a bigger region. To change it, drag the number, or click it, type a number and press `Enter`. The change applies to the next click. It does not change measurements that exist.

![Two wand regions made with the same seed: tolerance 10 and tolerance 20](img/06/tolerance.png)

*Same seed, same slice. Tolerance 10 (left) selects 3282 voxels. Tolerance 20 (right) selects 11451 voxels and the whole structure.*

![The tolerance field while a number is typed](img/06/tolerance-typed.png)

*The **Tolerance** field in edit mode.*

<a id="measure.smoothing"></a>
#### Smoothing

**In short:** **Smoothing** averages the noise before the wand compares pixels. Use 1 to 3 px on noisy data. The start value is 0 (off).

**Details**

**Smoothing** is a number of pixels. The range is 0 to 10 px. The start value is 0, which means off. To change it, drag the number, or click it, type a number and press `Enter`. The change applies to the next click. It does not change measurements that exist.

![The Smoothing field in edit mode](img/06/smoothing-typed.png)

*The **Smoothing** field in edit mode. The number is 3 px.*

With **Smoothing** N bigger than 0, the program makes a smoothed copy of the slice:

1. Each pixel becomes the mean of the square of (2N + 1) x (2N + 1) pixels around it.
2. The program does this two times.
3. A pixel past the border of the slice has the value of the nearest border pixel.

The wand then compares the smoothed value of each pixel with the smoothed value at the seed. The rule is the same as before: a pixel joins the region when its value is from V minus the tolerance to V plus the tolerance. One noisy pixel under the pointer does not decide the result. Single noisy pixels do not make holes.

Only the comparison uses the smoothed copy. The slice image does not change. The numbers of the measurement come from the raw pixels:

| Number | Source |
|---|---|
| Area | The number of pixels in the region, times the voxel area. |
| Length | The perimeter of the region, as without smoothing. |
| Mean ± sd, min, max | The raw voxel values. |

![The same click with Smoothing 0 and Smoothing 3](img/06/smoothing.png)

*Slice 300, same seed, **Tolerance** 14. **Smoothing** 0 (left): 63 015 voxels, area 3.161 mm², perimeter 354.3 mm. **Smoothing** 3 (right): 87 236 voxels, area 4.377 mm², perimeter 15.54 mm. The region is one shape with a few small holes.*

Which value to use:

| Smoothing | Use |
|---|---|
| 0 | Clean data with a high contrast, and structures of a few pixels. |
| 1 to 3 px | Noisy data. Start with 2. |
| 4 px or more | Only a large structure with a wide, clear edge. |

Smoothing has side effects. It rounds sharp corners. It removes details that are smaller than about N pixels. In the tests of the program, a clean square of 20 x 20 pixels loses at most 1 % of its pixels with **Smoothing** 1, and about 14 % with **Smoothing** 4. The pixels are lost at the corners. The straight sides do not move.

Use a radius that is much smaller than the structure. If the radius is near the size of the structure, the smoothed value at the seed moves towards the value of the surroundings. The region can then flow out. The outline stays on the true edge when **Tolerance** is about half of the difference in intensity between the structure and its surroundings. A smaller **Tolerance** moves the outline inwards a little.

![The same click with Smoothing 1 and Smoothing 4](img/06/smoothing-radius.png)

*Same seed, **Tolerance** 14. **Smoothing** 1 (left): 85 424 voxels, perimeter 55.81 mm. The region still has many small holes. **Smoothing** 4 (right): 98 622 voxels, perimeter 23.52 mm. The region flows out through a narrow neck at the left.*

NOTE: Smoothing takes about 0.3 seconds more on a slice of 4000 x 4000 pixels. On the example dataset you do not see the delay.

#### Diagonal neighbours

<a id="measure.diagonal"></a>
Without the check box, the region grows over the four sides of each pixel. On noisy data the region then often stops at pixels that touch only at a corner. With the check box on, the region also grows across corners.

![The same click with Diagonal neighbours off and on](img/06/diagonal.png)

*Tolerance 12 in both pictures. Off: 4698 voxels, perimeter 30.58 mm. On: 7204 voxels, perimeter 53.94 mm. The region reaches the second lobe.*

#### The wand on noisy data

Noise is a problem for the wand. Without **Smoothing**, the wand compares each pixel with the value of the seed pixel. If the noise is as big as the difference between the structure and its surroundings, the region has holes (pixels that are outside the range). The result also depends on the noise in the one seed pixel.

In the example data, the noise (standard deviation) of a dense structure is about 6.6 grey values. The difference to the material around it is about 12 grey values. **Tolerance** 14 without **Smoothing** gives a ragged region with a perimeter of 354.3 mm. The status bar then shows the hint "The outline is ragged: increase Smoothing". The hint shows when **Smoothing** is 0 and the region has many holes or a very long outline.

The solution is **Smoothing**. Set it to 3 px, and click the same seed again (see the first picture of [Smoothing](#measure.smoothing)). The region is one shape, and its perimeter is 15.54 mm.

![Magic wand with Smoothing 3 and polygon on the same dense structure](img/06/noise.png)

*Left: wand, **Tolerance** 14, **Smoothing** 3. The region has 87 236 voxels, an area of 4.377 mm² and a perimeter of 15.54 mm. Right: a polygon with 14 corners around the same structure. The area is 5.129 mm² and the perimeter is 8.388 mm.*

The two results are different. The polygon follows your clicks. It includes some material outside the dense structure, and its area is bigger. The wand follows the edge of the structure. The wand perimeter is longer, because the edge is not straight.

Use the wand where a structure has a clear intensity difference to its neighbours. Increase **Smoothing** when the region is ragged, and look at the outline. Use a polygon where a structure has no clear intensity difference to its neighbours. The wand cannot find an edge that is not in the data.

<a id="labels"></a>
## Labels

**In short:** A label is the name of a structure. Many measurements can have the same label, for example one outline on each slice of one structure. Measurements with the same label share one colour and one set of totals.

**Details**

A label is a text of up to 60 characters. Tabs and line breaks become spaces. Two labels are the same label if they differ only in capital letters or in spaces at the start or the end. "Oval A", "oval a" and " oval A " are one label. The program keeps the spelling of the label that exists. Example: you type "OVAL A" and "oval A" exists. The program stores "oval A".

### Label new measurements as

Type a name in the field at the top of the **Measure** section. Each new measurement gets this label. The program reads the text when you finish a shape. A new measurement with a name that exists joins the label. The field shows "none (unlabelled)" when it is empty.

| Control | Function |
|---|---|
| **Label new measurements as** | The text field. Type the name. |
| Drop-down arrow | The pick-list of the labels in use. Click a name to put it in the field. The arrow is grey when no label exists. |
| **Clear** (small button) | Empties the field. New measurements get no label. |

To label the outline of one structure on many slices:

1. Click the **Label new measurements as** field.
2. Type the name, for example `oval A`.
3. Select a tool and draw on a slice.
4. Go to the next slice and draw again.

Each measurement shows the name in the list, and the name and id on the slice image.

NOTE: When you click the **Label new measurements as** field, the program selects the old name. Typing then replaces the name. Click **Clear** to remove the name.

<a id="measure.label"></a>
### Change the label of a measurement

The list has a label field in each row. Click it, type a name, and press `Enter`. The program stores the name when you press `Enter`, when you click outside the field, or when you click a name in the pick-list. `Esc` restores the old name. An empty field removes the label.

When you click a label field that has a name, the program selects the whole name. If you type, the new text replaces the old name.

While you type, a pick-list shows the labels that contain your text. It shows up to 8 names, each with its colour square. Press `Down` and `Enter`, or click a name, to use it.

![The pick-list under a label field with two numbered pointers](img/06/picklist.png)

*The user typed "oval" in the label field of the last row. The pick-list shows four labels.*

| No. | Control | Function |
|---|---|---|
| 1 | Label field of a row | Type the name here. |
| 2 | Pick-list | Click a name, or use `Down` and `Enter`. |

![The label field before and after a name was picked](img/06/pick.png)

*Before: "oval" is typed. After `Down` and `Enter`: the measurement has the label "oval A" and the colour of this label.*

### Colours

Each label has a colour. The colour square is next to the id in the list and in the pick-list. The shapes on the slice image have the colour of their label. The program has 14 colours. After 14 labels the colours repeat. A label keeps its colour as long as a measurement has it. A new label gets the lowest free colour. Shapes without a label have the colour of their kind. A line is yellow, a freehand line is cyan, a polygon is green and a wand region is pink.

<a id="list"></a>
## The list

**In short:** The list shows each measurement in one row. Click a row to select it and to see its slice.

**Details**

The list is under the tool row. The list has a table with one row for each measurement, in the order you made them. The table has its own scroll bars.

![The list with eleven numbered pointers](img/06/list.png)

*The list with four measurements. The measurement with the id 13 is selected.*

| No. | Control | Function |
|---|---|---|
| 1 | **Coordinates** | The unit of the x, y, z columns. |
| 2 | **Stats** | Shows or hides the mean ± sd column. |
| 3 | **xyz** | Shows or hides the x, y, z columns. |
| 4 | **All**, **By label** | The view of the list. |
| 5 | **x** (small button) | Deletes this measurement. |
| 6 | Row | Click to select. |
| 7 | Label field | The label of the measurement. |
| 8 | **Go to slice** | Shows the slice of the selected measurement. |
| 9 | **Copy table** | Copies the table to the clipboard. |
| 10 | **Export CSV...** | Saves the table as a file. |
| 11 | **Clear** | Deletes all measurements. |

The columns:

![The column headers of the list with eight numbered pointers](img/06/list-columns.png)

*The column headers.*

| No. | Column | Meaning |
|---|---|---|
| 1 | <a id="measure.col.id"></a>**id** | The number of the measurement, with the colour square of its label. The square is hollow when the measurement has no label. |
| 2 | <a id="measure.col.label"></a>**label** | The label. You can edit it. |
| 3 | <a id="measure.col.kind"></a>**kind** | Line, Freehand, Polygon or Wand. |
| 4 | <a id="measure.col.slice"></a>**slice** | The plane and the slice number of the loaded volume, for example `XY 300`. |
| 5 | <a id="measure.col.length"></a>**length** | Length of a line or freehand line. Perimeter of a polygon or wand region. |
| 6 | <a id="measure.col.area"></a>**area** | Area of a polygon or wand region. A dash for a line. |
| 7 | <a id="measure.col.stats"></a>**mean ± sd** | The mean and the standard deviation of the raw voxel values. The standard deviation is the population value (divided by n). |
| 8 | <a id="measure.col.xyz"></a>**x, y, z** | The position of the anchor point in the selected unit. |

The program shows lengths in nm, µm or mm, and areas in µm² or mm², with 4 significant digits. A dash means that the value does not exist for this kind.

### Select a row and go to its slice

<a id="measure.row"></a>
Click a row to select the measurement. The shape on the slice image gets a halo. If the slice of the measurement is not on screen, the program goes to that plane and slice. If you see the slice already, nothing moves. A double-click on a row always goes to the slice. The tooltip of a row says this.

<a id="measure.goto"></a>
The **Go to slice** button shows when a measurement is selected. It does the same as a double-click. In **Ortho**, the crosshair moves to the anchor of the measurement.

![A slice on the screen before and after a click on a row of another slice](img/06/jump.png)

*Left: slice 270 on screen. After a click on a row of slice 300, the slice image shows slice 300 and the shapes of that slice.*

<a id="measure.delete"></a>
### Delete one measurement

Click the small **x** at the left of a row. The program removes the measurement. The ids of the other measurements do not change.

<a id="measure.clear"></a>
### Clear

Click **Clear**. The button changes to **Really clear 4?** and a **Cancel** button shows. Click **Really clear 4?** to delete all measurements. Click **Cancel** to keep them.

CAUTION: **Clear** cannot be undone.

![The Clear button with its confirmation](img/06/clear-confirm.png)

*After a click on **Clear**, the program asks for a confirmation.*

NOTE: The table has a scroll area of 240 pixels height. It shows about 9 rows. When a measurement becomes selected, the list scrolls so that its row is in view. This happens for a new measurement and for a measurement that you click on the slice.

<a id="coordinates"></a>
## Coordinates

**In short:** Each measurement has an xyz position. Choose the unit of the position in the **Coordinates** list: micrometres, source voxels or loaded voxels.

**Details**

<a id="measure.coords"></a>
The position is the anchor point. For a line it is the middle. For a freehand line it is the point half way along the path. For a polygon or a wand region it is the centre. The three units are:

| Unit | Meaning |
|---|---|
| µm | The distance from the corner of the source dataset, in micrometres. A voxel centre is at (index + 0.5) x voxel size. |
| source voxels | The voxel index in the full-resolution source dataset. The program accounts for decimation and region of interest. The centre of a voxel has an integer number. |
| loaded voxels | The voxel index in the volume that the program loaded. The centre of a voxel has an integer number. |

Example: the data was loaded with decimation 1/2. One loaded voxel is 2 source voxels. A position of 926.9 loaded voxels is the same place as 1854.2 source voxels. In micrometres the position is (926.9 + 0.5) x 7.083 µm = 6569 µm. The list shows 6568.5 µm. The exact voxel size is 7.083 µm.

![The list with the unit µm and with the unit source voxels](img/06/coords.png)

*Left: the unit list is open. Right: the unit is "source voxels". The column headers change to x (vox), y (vox) and z (vox).*

<a id="measure.stats"></a>
<a id="measure.xyz"></a>
The **Stats** check box shows or hides the **mean ± sd** column. The **xyz** check box shows or hides the three position columns. Both are on at the start. They change only the screen. Copy and export always have all columns.

![The list with Stats and xyz on and off](img/06/stats-xyz.png)

*Left: **Stats** and **xyz** on. Right: both off.*

<a id="by-label"></a>
## By label

**In short:** **By label** groups the measurements by label. Each group shows the totals of one structure: the number of measurements, the total length, the total area and a volume estimate.

**Details**

<a id="measure.view.all"></a>
<a id="measure.view.by-label"></a>
Click **All** for one table with all measurements. Click **By label** for one block for each label. The block of measurements without a label is last, with the title "(no label)". The (i) button next to the views opens this chapter.

Compare the two pictures: the **All** view is in [The list](#list), and the **By label** view is below.

![The By label view with nine numbered pointers](img/06/bylabel.png)

*The **By label** view. The arrow at the left of a name folds the group.*

| No. | Control | Function |
|---|---|---|
| 1 | <a id="measure.group.tick"></a>Check box | Ticks the label for a merge. |
| 2 | <a id="measure.group.title"></a>Label name | The name of the label, with its colour square. Click it to emphasise the label on the slice. |
| 3 | Count | The number of measurements, for example "3 meas.". |
| 4 | Area | The sum of the areas of the polygons and the wand regions. |
| 5 | <a id="measure.group.volume"></a>Volume | The volume estimate. |
| 6 | <a id="measure.group.rename"></a>**Rename** | Changes the label name. |
| 7 | <a id="measure.group.merge-into"></a>**Merge into** | Moves the measurements to another label. |
| 8 | <a id="measure.group.copy"></a>**Copy summary** | Copies the totals to the clipboard. |
| 9 | <a id="measure.group.export"></a>**Export summary CSV...** | Saves the totals as a file. |

A group shows "length" when it has a line or a freehand line. It shows "area" when it has a polygon or a wand region.

### Emphasise a label

Click the name of a label. The program draws all measurements of this label on the slice with thick lines. The other measurements stay thin. Select one measurement to end the emphasis. The tooltip of the name says this.

![The slice before and after a click on the name shape A](img/06/emphasis.png)

*Before: all lines are thin. After a click on the name shape A: the two lines of this label are thick.*

### The volume estimate

The program estimates a volume when a label has areas on two or more different slices of one plane. The slices can be far from each other. The rule:

1. The program adds the areas on the same slice.
2. It sorts the slices. The slice numbers are z1 to zn and the areas are A1 to An.
   The letter t is the voxel size across the plane.
3. For each two neighbour slices it adds (Ai + Ai+1) / 2 x (zi+1 - zi) x t.
   This is the mean area times the distance.
4. It adds half a slice at each end: (A1 + An) / 2 x t.

When you measure every slice, the result is the sum of all areas times t. If a label has areas in more than one plane, the program uses the plane with the most slices. When planes have the same number, it takes XY, then XZ, then YZ. A hover on the volume shows the tooltip "Estimated from 6 slices in the XY plane".

![The tooltip of the volume](img/06/volume-tip2.png)

*The tooltip of the volume estimate.*

The accuracy depends on the number of slices. In the tests of the program, a ball outlined on every slice gives a volume about 0.2 % too small. A ball outlined on every fourth slice gives a volume about 6 % too small. The areas of a wand region can be too small when the region has holes. Use **Smoothing** to remove the holes. See [The wand on noisy data](#measure.tool.wand).

Example: the label "oval A" has six wand regions on the slices 270, 276, 282, 288, 294 and 300. The areas are 790 570, 625 613, 723 694, 667 605, 637 905 and 574 490 µm². The step between slices is 6. The sum of the areas is 4.020 mm², the number that the group shows. By the rule, the volume is (20.025 + 0.683) mm² x 7.083 µm = 0.1467 mm³. The group shows 0.1467 mm³.

<a id="merge"></a>
## Merge and rename

**In short:** Use **Rename** to change a label name on all its measurements. Use **Merge into** or the check boxes to join two or more labels into one.

**Details**

All three actions work in the **By label** view. They change the label of all measurements of the group. The program shows what it did in the status bar.

### Merge into

<a id="measure.merge-into"></a>
1. Click **Merge into** in the block of a label.
2. Click the name of the label that stays.

The menu lists all other labels with their colour squares. The measurements of this block move to the label that you click. The target keeps its name and colour.

![The By label view before and after oval C was merged into oval B](img/06/merge-into.png)

*Before: three groups. After: oval C is part of oval B. oval B now has three measurements and a volume of 0.0621 mm³.*

### Merge ticked labels

<a id="measure.merge"></a>
1. Tick two or more labels with the check boxes.
2. Check the label in the **Merge N labels into** list. It is the label that stays.
3. Click **Merge**.

The bar "Merge 2 labels into" shows above the groups when two labels are ticked. The list starts with the label that you ticked first. All other ticked labels move to it. The ticks are cleared.

![Two labels ticked and the merge bar, and the result after Merge](img/06/merge-ticked.png)

*Left: oval A and oval B are ticked. Right: after **Merge**, oval A has six measurements and a volume estimate from six slices.*

### Rename

1. Click **Rename** in the block of the label.
2. Type the new name. The field opens with the old name selected, so the new name replaces it.
3. Press `Enter`.

The program changes the label of all measurements of the group. `Esc` cancels. An empty name or the same name changes nothing. A change of only capital letters changes the spelling.

If the new name is the name of another label, the program asks: "Merge into existing label ...?". Click **Merge** to join the two labels. Click **Cancel** to stop. The target label keeps its spelling and colour.

![The confirmation after a rename onto an existing label and the result after Merge](img/06/rename-join.png)

*Left: the group "oval A1" was renamed to "oval a". Right: after **Merge** the line is part of "oval A". The group now shows a length, an area and a volume.*

<a id="measure.ortho"></a>
## Measuring in Ortho

**In short:** In **Ortho** you can draw in each of the three panes. The measurement belongs to the slice of the pane in which you draw.

**Details**

Select **Line**, **Freehand**, **Polygon** or **Magic wand**, and draw in any pane. The list shows the plane in the **slice** column, for example `XZ 1078`. A shape shows in its pane when the pane has the same slice. Only one shape can be in progress. If you start a shape in another pane, the program cancels the unfinished shape.

![The Ortho layout with a line in the XZ pane and a polygon in the YZ pane](img/06/ortho-measure.png)

*A line in the XZ pane and a polygon in the YZ pane, both with the label "oval A". The window shows the full layout.*

![The list with the two measurements](img/06/ortho-measure-list.png)

*The list shows the planes XZ 1078 and YZ 1008.*

The lengths and areas use the voxel size of the axes of the pane. The volume estimate uses the plane with the most slices. Use the **Pointer** tool to move the crosshair. Click **Go to slice** to move the crosshair to the anchor point of the selected measurement.

<a id="measure-export"></a>
## Copy and export

**In short:** Copy the list to paste it into a spreadsheet, or save it as a CSV file. The group totals have their own buttons.

**Details**

<a id="measure.copy"></a>
<a id="measure.export"></a>
| Button | Result |
|---|---|
| **Copy table** | Copies all measurements to the clipboard as text with tab separators. You can paste it into a spreadsheet. |
| **Export CSV...** | Opens a file window "Export measurements". The proposed name is `<dataset name>_measurements.csv`. |
| **Copy summary** | Copies the totals of each label. It shows in the **By label** view. |
| **Export summary CSV...** | Opens a file window. The proposed name is `<dataset name>_measurement_summary.csv`. |

The tables have all columns, also when you hide columns on the screen. The decimal separator is a point. An empty cell means that the value does not exist for this kind. The program quotes a text with a comma or a quotation mark in a CSV file.

The table of measurements has 32 columns:

| Column | Meaning |
|---|---|
| `id` | The id of the measurement. |
| `label` | The label. Empty without a label. |
| `type` | Line, Freehand, Polygon or Wand. |
| `plane` | XY, XZ or YZ. |
| `slice` | The slice number in the loaded volume. |
| `slice_source` | The slice number in the source dataset. |
| `length_um` | Length or perimeter, in µm. |
| `area_um2` | Area, in µm². Empty for a line. |
| `pixels` | The number of voxels in the statistics (samples on a line, voxels in an area). |
| `mean`, `sd` | Mean and standard deviation of the raw values. |
| `min`, `max` | The smallest and the biggest raw value. |
| `angle_deg` | The angle of a straight line. Empty for other kinds. |
| `anchor_x_um`, `anchor_y_um`, `anchor_z_um` | The anchor point, in µm. |
| `anchor_x_vox`, `anchor_y_vox`, `anchor_z_vox` | The anchor point, in source voxels. |
| `start_x_um` ... `start_z_vox` | The first point of a line or freehand line (six columns, same order). Empty for other kinds. |
| `end_x_um` ... `end_z_vox` | The last point (six columns). Empty for other kinds. |

The table of totals (the summary) has 10 columns:

| Column | Meaning |
|---|---|
| `label` | The label. "(no label)" for the measurements without a label. |
| `count` | The number of measurements. |
| `ids` | The ids, separated by spaces. |
| `total_length_um` | The sum of the lengths of lines and freehand lines. |
| `total_area_um2` | The sum of the areas of polygons and wand regions. |
| `pixels` | The number of voxels in these areas. |
| `mean` | The mean of the raw values in these areas, weighted by the number of voxels. |
| `volume_um3` | The volume estimate, in µm³. |
| `volume_plane` | The plane of the estimate: XY, XZ or YZ. |
| `volume_slices` | The number of slices used. |

The file windows and the clipboard are part of Windows. This manual does not show them.

<a id="clears"></a>
## When the list clears

**In short:** The list belongs to the loaded volume. The program clears it when you load another volume. While only the preview is loaded, measuring is off.

**Details**

The positions of the measurements are valid only for one volume. The program keeps the list when these are the same: the dataset, the size, the decimation, the region of interest and the voxel size. An example is a reload. In all other cases it clears the list. A message in the status bar tells how many measurements it removed. Export the table before you load another dataset or change the decimation or the region.

When the program shows the low-resolution preview, the **Measure** section shows the text "Measuring is off: full resolution is still loading." The section is grey and the tool changes to **Pointer**. Wait until the full volume is loaded. See [Get started](01-get-started.md).

If you cancel a load, only the preview stays loaded. The overlay and the **Measure** section then show "Measuring is off: only the preview is loaded. Open the dataset again for full resolution." Open the dataset again to measure.

<a id="limits-06"></a>
## Limits

- The magic wand compares each pixel with the pixel that you click. On noisy data the region can be ragged. Increase **Smoothing** to 1 to 3 px.
- **Smoothing** rounds sharp corners and removes details smaller than about N pixels. If the radius is near the size of the structure, the region can flow out into the material around. Use a small radius, or use a polygon.
- **Smoothing** changes only the next click. It does not change measurements that exist.
- The program does not use an id again, also after **Clear**. The first measurement after **Clear** does not start at id 1 again.
- The **Clear** button cannot be undone. Export the table first.

## See also

- [Slices](05-slice-view.md) - the planes, the slice number, the window and **Ortho**.
- [Menus and tools](07-menus-and-tools.md) - the menu entries.
- [Tutorials](08-tutorials.md) - the measurement tutorial.
