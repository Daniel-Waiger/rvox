# Tutorials

This chapter has three tutorials. Each tutorial takes you from an empty window to a finished result. Each tutorial has a video that does the same steps.

All tutorials use the example dataset: a specimen in a container, 2016 x 2016 x 878 voxels, 7.08 µm per voxel. You can use your own dataset, but the numbers in your window are then different.

| No. | Tutorial | What you make | Time | Video |
|---|---|---|---|---|
| 1 | [Look at a dataset](#tutorial.1) | Open a dataset. Use the **3D view** and the **Slice view** tabs. | 10 minutes | [Video 1](video/01-look-at-a-dataset.mp4) (2 min) |
| 2 | [Measure a structure](#tutorial.2) | Measure a structure on five slices. Read the volume. Export the tables. | 20 minutes | [Video 2](video/02-measure-a-structure.mp4) (3 min) |
| 3 | [Make a movie](#tutorial.3) | Make a turntable and your own camera path. Export an MP4 movie. | 15 minutes | [Video 3](video/03-make-a-movie.mp4) (2.5 min) |

In this chapter:
[Before you start](#before-you-start) -
[Tutorial 1](#tutorial.1) -
[Tutorial 2](#tutorial.2) -
[Tutorial 3](#tutorial.3) -
[See also](#see-also)

<a id="before-you-start"></a>
## Before you start

- The windows in the pictures are 1280 x 720 pixels. Your window can be larger. Then more of the side panel is visible.
- A click is a click with the left button. Other buttons are named.
- The side panel has sections. Click the header of a section to open it or to close it. Close the sections that you do not need. Then the other sections fit in the window.
- To scroll the side panel, turn the wheel when the pointer is on the side panel.
- On the **Slice view** tab the **Dataset** section is closed at the start, and the side panel is 860 pixels wide.

NOTE: The videos show a pointer and subtitles. The program draws them only in the videos.

---

<a id="tutorial.1"></a>
## Tutorial 1: Look at a dataset

[![Video 1: Look at a dataset. A frame of the video with the title.](img/08/video-01.jpg)](video/01-look-at-a-dataset.mp4)

*Click the picture to play the video (2 minutes).*

**What you learn**

- How to open a dataset and read its size.
- How to turn, move and zoom the 3D view.
- How to choose a render mode, a preset and an intensity window.
- How to cut into the volume and how to undo the cut.
- How to use the **Slice view** tab with one plane and with **Ortho**.

**What you need**

- The example dataset (or your own dataset).
- About 10 minutes.

### Part A: Open the dataset

1. Click **File**, then **Open folder...**.

   The program shows a Windows window where you choose a folder.

2. Choose the dataset folder. Click **Select Folder**.

   The program loads the dataset and shows the volume in the **3D view**.

![The window of RVox with the 3D view. Four pointers show the tab strip, the 3D view, the side panel and the flight recorder.](img/08/t1-layout-annot.png)

*The window after the load.*

| No. | Control | Function |
|---|---|---|
| 1 | Tab strip | **3D view** and **Slice view**. |
| 2 | 3D view | The picture of the volume. |
| 3 | Side panel | The sections, for example **Dataset**. |
| 4 | Flight recorder | The timeline for movies (Tutorial 3). |

3. Read the **Dataset** section.

   The section shows **Dimensions**, **Voxel size** and **Physical size**.

![The Dataset section. Three pointers show Dimensions, Voxel size and Physical size.](img/08/t1-dataset-annot.png)

*The Dataset section of the example dataset.*

| No. | Control | Function |
|---|---|---|
| 1 | **Dimensions** | The number of voxels in X, Y and Z: 2016 x 2016 x 878. |
| 2 | **Voxel size** | The edge of one voxel: 7.08 µm. |
| 3 | **Physical size** | The size of the volume: 14.279 mm x 14.279 mm x 6.219 mm. |

4. Click the **Dataset** header.

   The section closes. The other sections move up.

### Part B: The 3D view

5. Drag with the left button in the 3D view.

   The volume turns.

6. Drag with the right button in the 3D view.

   The volume moves.

7. Turn the wheel in the 3D view.

   The volume becomes larger or smaller.

8. Double-click the 3D view.

   The program shows the whole volume again.

![Two pictures of the 3D view: Before and After the turn, the move and the zoom.](img/08/t1-view-ba.png)

*Before and after: turn, move and zoom.*

9. In the **Render** section, click the **Mode** list.

   The list shows five modes.

![The Render section with the Mode list open. Two pointers show the list and the entry Max intensity (MIP).](img/08/t1-mode-list-annot.png)

*The Mode list.*

| No. | Control | Function |
|---|---|---|
| 1 | **Mode** | The list of render modes. |
| 2 | **Max intensity (MIP)** | Shows the brightest voxel on each ray. |

10. Click **Max intensity (MIP)**.

    The 3D view shows the brightest voxels. The picture looks like an X-ray.

![Two pictures of the 3D view. Before: Composite. After: Max intensity (MIP).](img/08/t1-mode-ba.png)

*Before and after: the render mode.*

11. Click the **Mode** list. Click **Composite**.

    The 3D view shows the volume with colour and opacity again.

12. Click the **Render** header.

    The section closes. The **Transfer function** section moves up.

13. Turn the wheel on the side panel to scroll down.

    The side panel shows the **Presets** list.

14. Click the **Presets** list.

    The list shows the presets.

![The Transfer function section with the Presets list open. Two pointers show the list and the entry Hot metal.](img/08/t1-preset-list-annot.png)

*The Presets list.*

| No. | Control | Function |
|---|---|---|
| 1 | **Presets** | The list of presets. |
| 2 | **Hot metal** | A preset with orange and yellow colours. |

15. Click **Hot metal**.

    The 3D view shows the container in orange and the specimen in yellow.

![Two pictures of the 3D view. Before: grey. After: the Hot metal preset.](img/08/t1-preset-ba.png)

*Before and after: the preset.*

16. Turn the wheel on the side panel to scroll up.

    The side panel shows the **Window** values and the histogram.

![The Window values of the transfer function. Two pointers show the lower Window value and the histogram handles.](img/08/t1-window-field-annot.png)

*The intensity window.*

| No. | Control | Function |
|---|---|---|
| 1 | Lower **Window** value | The lowest intensity that the 3D view shows. |
| 2 | Histogram handles | Drag a handle to change the window. |

17. Click the lower **Window** value. Type 25. Press `Enter`.

    The container disappears. The 3D view shows the specimen.

NOTE: The **Window** is shared with the **Slice view** tab. Tutorial 2 shows the effect.

![Two pictures of the 3D view. Before: window from 1. After: window from 25.](img/08/t1-window-ba.png)

*Before and after: the lower value of the window is 25.*

18. Click the **Transfer function** header.

    The section closes. The **Camera** section is visible.

19. In the **Camera** section, click **Iso**.

    The 3D view shows the standard isometric view. The cut in the next steps is then easy.

20. Click the **Clipping** header.

    The section opens and shows the clipping box.

21. Hold `Shift`. Drag the top face of the box down.

    The box face moves down. The program removes the volume above the face.

22. Read the **Z (slices)** max value.

    The value is smaller than 1.000. The 3D view shows the cut.

![Two pictures of the 3D view with the Clipping section. Before: no cut. After: the top face is pushed down and Z max is smaller.](img/08/t1-cut-ba.png)

*Before and after: the cut.*

23. Click **Reset box**.

    The 3D view shows the whole volume again.

NOTE: `Shift` + double-click in the 3D view also removes all cuts.

### Part C: The Slice view

24. Click the **Slice view** tab.

    The program shows one slice image in the left area. The **Dataset** section is closed on this tab. The **Slice view** and **Measure** sections are at the top.

![The Slice view tab. Four pointers show the tab, the plane buttons, the Slice slider and the slice image.](img/08/t1-slice-annot.png)

*The Slice view tab.*

| No. | Control | Function |
|---|---|---|
| 1 | **Slice view** tab | Shows the slices. |
| 2 | **Plane** | **XY**, **XZ**, **YZ** and **Ortho**. |
| 3 | **Slice** | The slice number. It starts at 0. |
| 4 | Slice image | One slice of the volume. |

25. Turn the wheel towards you on the slice image.

    Each wheel step moves one slice on. The slice number gets higher.

![Two slice images. Before: slice 439. After: slice 447.](img/08/t1-slice-ba.png)

*Before and after: eight wheel steps.*

26. Drag the **Slice** slider to the right.

    The slice number gets higher. The slice image changes.

27. Click **XZ**.

    The slice image shows a slice across the Y axis.

![Two slice images. Before: plane XY. After: plane XZ.](img/08/t1-plane-ba.png)

*Before and after: the plane changes from XY to XZ.*

28. Click **Ortho**.

    The program shows three panes (XY, YZ and XZ) and the crosshair read-out.

![The Slice view tab in Ortho. Four pointers show the Ortho button, the XY pane, the XZ pane and the crosshair read-out.](img/08/t1-ortho-annot.png)

*The Ortho layout.*

| No. | Control | Function |
|---|---|---|
| 1 | **Ortho** | Shows three planes together. |
| 2 | XY pane | The slice across Z. |
| 3 | XZ pane | The slice across Y. |
| 4 | Crosshair read-out | The voxel under the crosshair. |

29. Drag in the XY pane.

    The crosshair moves. The other two panes show the slices under the crosshair.

![Two Ortho layouts. Before and After the crosshair moves.](img/08/t1-ortho-ba.png)

*Before and after: the crosshair moves.*

**Check your result**

- The **3D view** shows the specimen in orange and yellow, without the container.
- After step 23 the whole volume is visible again.
- The **Slice view** tab shows three panes with a crosshair. The read-out shows new numbers after step 29.

**Where to read more**

[Dataset](01-get-started.md#dataset) -
[Tabs](01-get-started.md#tabs) -
[Orbit](02-3d-view.md#viewport.orbit) -
[Pan](02-3d-view.md#viewport.pan) -
[Zoom](02-3d-view.md#viewport.zoom) -
[Fit](02-3d-view.md#viewport.fit) -
[Mode](02-3d-view.md#render.mode) -
[Presets](03-transfer-function.md#tf.presets) -
[Window](03-transfer-function.md#tf.window) -
[Carving](02-3d-view.md#viewport.carve) -
[Clipping box](02-3d-view.md#clip.box) -
[Iso](02-3d-view.md#camera.view.iso) -
[Slice view](05-slice-view.md#slice) -
[Ortho](05-slice-view.md#slice.ortho) -
[Crosshair](05-slice-view.md#slice.crosshair)

---

<a id="tutorial.2"></a>
## Tutorial 2: Measure a structure

[![Video 2: Measure a structure. A frame of the video with the title.](img/08/video-02.jpg)](video/02-measure-a-structure.mp4)

*Click the picture to play the video (3 minutes).*

**What you learn**

- How to measure a distance with **Line**.
- How to outline a structure with **Polygon** and with **Magic wand**, and how **Smoothing** helps on noisy data.
- How to give measurements a label and how to use one label on many slices.
- How to read the totals and the volume in the **By label** list.
- How to rename and merge labels, and how to export the tables.

**What you need**

- The example dataset (or your own dataset).
- About 20 minutes.

The structure in this tutorial is a bright, dense structure with an oval shape. It is visible on the slices 450 to 520 of the example dataset.

### Part A: Prepare the slice

1. Open the dataset: **File**, **Open folder...**. Choose the dataset folder.

   The program shows the volume in the **3D view**.

2. Click the **Slice view** tab.

   The program shows one slice image. The **Dataset** section is closed on this tab.

3. Click the slice number. Type 480. Press `Enter`.

   The slice image shows slice 480. The slice image has the text **XY slice 480 / 877**.

![The slice image and the Slice view section. Two pointers show the slice number and the slice image.](img/08/t2-slice-annot.png)

*Slice 480.*

| No. | Control | Function |
|---|---|---|
| 1 | Slice number | Click it, type a number and press `Enter`. |
| 2 | Slice image | Shows slice 480. |

4. Click the **Slice view** header.

   The section closes. The **Measure** section moves up.

5. Hold `Ctrl`. Turn the wheel on the dense structure.

   The slice image becomes larger around the pointer.

![Two slice images. Before: the whole slice. After: zoomed in on the dense structure.](img/08/t2-zoom-ba.png)

*Before and after: zoom.*

### Part B: Measure a distance with Line

6. In the **Measure** section, click **Line**.

   The hint text changes. It says that you press, drag and release.

7. Drag across the dense structure.

   The program draws the line. It adds a row with id 1 to the list.

![The Measure section after the first measurement. Three pointers show the Line tool, the length and the xyz columns.](img/08/t2-line-annot.png)

*The first measurement.*

| No. | Control | Function |
|---|---|---|
| 1 | **Line** | The tool for a straight line. |
| 2 | **length** | The length of the line. |
| 3 | **x, y, z** | The position of the measurement, in µm. |

### Part C: Outline with Polygon

8. Click **Polygon**.

   The hint text says that you click the corners.

9. Click the corners around the dense structure, one after the other.

    The program draws the sides of the shape.

10. Double-click the last corner.

    The program closes the shape. It adds a row with id 2. The **area** column shows the area.

![The Measure section after the polygon. Three pointers show the Polygon tool, the polygon on the slice image and the area column.](img/08/t2-polygon-annot.png)

*The polygon.*

| No. | Control | Function |
|---|---|---|
| 1 | **Polygon** | The tool for a closed shape. |
| 2 | Polygon | The shape on the slice image. |
| 3 | **area** | The area inside the shape. |

### Part D: Outline with Magic wand

11. Click **Magic wand**.

    The section shows the **Tolerance** value.

12. Click the **Tolerance** value. Type 7. Press `Enter`.

    The tolerance is 7 intensity units.

13. Click the **Smoothing** value. Type 5. Press `Enter`.

    The field shows 5 px. Smoothing averages the noise before the wand compares pixels.

NOTE: 5 px is right here because the structure is large (more than 2 mm across, some hundred pixels wide). A radius of 5 px is small against it. See the table in [Smoothing](06-measure.md#measure.smoothing).

14. Click inside the dense structure, away from its edge.

    The program marks the connected voxels of similar intensity. It adds a row with id 3.

![The Measure section after the Magic wand. Five pointers show the Magic wand tool, Tolerance, Smoothing, the marked region and the area column.](img/08/t2-wand-annot.png)

*The Magic wand region.*

| No. | Control | Function |
|---|---|---|
| 1 | **Magic wand** | The tool for a region of similar intensity. |
| 2 | **Tolerance** | A pixel joins the region when it is within this value of the pixel that you click. |
| 3 | **Smoothing** | The number of pixels that the program averages before it compares. 0 = off. |
| 4 | Region | The pixels that the program selected. |
| 5 | **area** | The area of the region. |

NOTE: The structure is only a little brighter than its surroundings. The wand region is one outline around the structure. It has a few small holes. The holes are pixels that are outside the tolerance.

CAUTION: Smoothing makes the wand less sensitive to the noise in the pixel that you click. A big **Tolerance** can still make the region too large. The region then covers the whole specimen. Click in the middle of the structure, and use a small **Tolerance**. If the region is too large, click **x** in its row, reduce **Tolerance** and try again.

![Two pictures of the Magic wand with the same click and Smoothing 5. Left: Tolerance 20, the region covers the whole specimen. Right: Tolerance 7, the region covers the structure.](img/08/t2-tolerance-ba.png)

*Before and after: Tolerance 20 and Tolerance 7.*

### Part E: Give the structure a label

15. Click the **label** field in the row of id 3. Type Oval. Press `Enter`.

    The program shows the label in the row. The row gets a colour. The structure on the slice image gets the same colour.

16. Click the **Label new measurements as** field. Type Oval. Press `Enter`.

    Each new measurement gets the label Oval.

![The label of the measurement and the Label new measurements as field. Two pointers show them.](img/08/t2-label-annot.png)

*The label.*

| No. | Control | Function |
|---|---|---|
| 1 | **label** field | The label of one measurement. |
| 2 | **Label new measurements as** | The label for the next measurements. |

NOTE: Measurements with the same label are one structure. The id of each measurement stays different.

### Part F: The same structure on more slices

17. Turn the wheel towards you 5 steps on the slice image.

    The slice image shows slice 485.

18. With **Magic wand**, click inside the structure.

    The program adds a measurement with id 4 and the label Oval.

19. Turn the wheel towards you 5 steps. Click inside the structure.

    The program adds id 5 on slice 490.

20. Click the **Label new measurements as** field. Type Oval B. Press `Enter`.

    The next measurements get the label Oval B.

NOTE: When you click the **Label new measurements as** field or the **label** field of a row, the program selects the old name. Your text replaces it.

21. Turn the wheel towards you 5 steps. Click inside the structure.

    The program adds id 6 on slice 495.

22. Turn the wheel towards you 5 steps. Click inside the structure.

    The program adds id 7 on slice 500.

NOTE: In the video the label Oval B shows how to merge two labels. In your work, use one label for one structure.

![The slice image and the list with seven measurements. The measurements of Oval and Oval B have different colours.](img/08/t2-list-annot.png)

*Seven measurements.*

| No. | Control | Function |
|---|---|---|
| 1 | Region on slice 500 | The newest measurement. |
| 2 | **label** column | Rows 3 to 5 have the label Oval. Rows 6 and 7 have the label Oval B. |
| 3 | **id** column | The ids 1 to 7. |

### Part G: Read the totals

23. Click **By label**.

    The list shows one block for each label. The block shows the count, the area and the volume.

24. Read the **volume** value of the label Oval.

    The value is the volume estimate. The program makes it from the areas on the slices.

![The By label list. Four pointers show By label, the label name, the volume and the Merge into button.](img/08/t2-bylabel-annot.png)

*The By label list.*

| No. | Control | Function |
|---|---|---|
| 1 | **By label** | Groups the measurements by label. |
| 2 | Label name | The name of the structure. |
| 3 | **volume** | The volume estimate of the label. |
| 4 | **Merge into** | Moves the measurements to another label. |

NOTE: The volume is the volume of the part between the first and the last outlined slice, with half a slice at each end. Here it is slice 480 to slice 500. It is not the volume of the whole structure. See [The volume estimate](06-measure.md#measure.group.volume).

NOTE: The program needs areas on two slices or more for a volume. A line has a length but no area. The line and the polygon in this tutorial have no label. They are in the block **(no label)**.

### Part H: Merge and rename

25. In the block of Oval B, click **Merge into**.

    A menu shows the other labels.

26. Click **Oval** in the menu.

    The program moves the two measurements to Oval. The block Oval has five measurements. The volume uses five slices.

![Two By label lists. Before: Oval and Oval B. After: only Oval with five measurements.](img/08/t2-merge-ba.png)

*Before and after: the merge.*

27. Click **Rename** in the block of Oval.

    A field opens. It shows the old name, and the old name is selected.

28. Type Dense structure. Press `Enter`.

    The new name replaces the old name. The label has a new name in all five rows.

NOTE: You can also tick two or more labels and click **Merge** in the bar that appears. Then you choose the label that stays.

### Part I: Export the tables

29. Turn the wheel on the side panel to scroll down.

    The buttons **Export CSV...** and **Export summary CSV...** are visible.

![The buttons below the list. Three pointers show Export CSV, Export summary CSV and Copy table.](img/08/t2-export-annot.png)

*The export buttons.*

| No. | Control | Function |
|---|---|---|
| 1 | **Export CSV...** | Saves one row for each measurement. |
| 2 | **Export summary CSV...** | Saves one row for each label. |
| 3 | **Copy table** | Copies the list. You can paste it into a spreadsheet. |

30. Click **Export summary CSV...**.

    Windows shows a window with the title **Export per-label summary**. The file name is the dataset name and `_measurement_summary.csv`.

31. Choose a folder. Click **Save**.

    The program writes the CSV file. You can open it in a spreadsheet program.

32. Click **Export CSV...**. Choose a folder. Click **Save**.

    The program writes the file. The default name is the dataset name and `_measurements.csv`.

**Check your result**

- The list has seven measurements. Five have the label Dense structure.
- The block Dense structure shows five measurements, an area (29.5 mm²) and a volume (0.8782 mm³ in the example dataset). The volume is for slices 480 to 500 only.
- The CSV files are in your folder.

**Where to read more**

[Measure](06-measure.md#measure) -
[Line](06-measure.md#measure.tool.line) -
[Polygon](06-measure.md#measure.tool.polygon) -
[Magic wand](06-measure.md#measure.tool.wand) -
[Tolerance](06-measure.md#measure.tolerance) -
[Smoothing](06-measure.md#measure.smoothing) -
[Label new measurements as](06-measure.md#measure.new-label) -
[By label](06-measure.md#measure.view.by-label) -
[Volume](06-measure.md#measure.group.volume) -
[Rename](06-measure.md#measure.group.rename) -
[Merge into](06-measure.md#measure.group.merge-into) -
[Tick to merge](06-measure.md#measure.group.tick) -
[Export CSV](06-measure.md#measure.export) -
[Export summary CSV](06-measure.md#measure.group.export) -
[Zoom and step](05-slice-view.md#viewer.navigate)

---

<a id="tutorial.3"></a>
## Tutorial 3: Make a movie

[![Video 3: Make a movie. A frame of the video with the title.](img/08/video-03.jpg)](video/03-make-a-movie.mp4)

*Click the picture to play the video (2.5 minutes).*

**What you learn**

- How to set up the picture: preset, window and cut.
- How to make a turntable and play it.
- How to make your own camera path with keyframes.
- How to export an MP4 movie and play it in your web browser.

**What you need**

- The example dataset (or your own dataset).
- About 15 minutes.

### Part A: Set up the picture

1. Open the dataset: **File**, **Open folder...**. Choose the dataset folder.

   The program shows the volume in the **3D view**.

2. Click the **Dataset** header. Click the **Render** header.

   Both sections close. The **Transfer function** section moves up.

3. Turn the wheel on the side panel to scroll down. Click the **Presets** list.

   The list shows the presets.

4. Click **Hot metal**.

   The 3D view shows the container in orange and the specimen in yellow.

![Two pictures of the 3D view. Before: grey. After: the Hot metal preset.](img/08/t3-preset-ba.png)

*Before and after: the preset.*

5. Turn the wheel on the side panel to scroll up.

   The side panel shows the **Window** values.

6. Click the lower **Window** value. Type 25. Press `Enter`.

   The container disappears. The 3D view shows the specimen.

7. Click the **Transfer function** header.

   The section closes.

8. In the **Camera** section, click **Iso**.

   The 3D view shows the isometric view.

9. Click the **Clipping** header.

   The section opens.

10. Hold `Shift`. Drag the top face of the box down.

    The program removes the volume above the face.

![Two pictures of the 3D view with the clipping box. Before: no cut. After: the top face is pushed down.](img/08/t3-cut-ba.png)

*Before and after: the cut.*

### Part B: Make a turntable

11. In the **Flight recorder**, click **Turntable**.

    The timeline shows seven keyframes and 6.00 s (180 frames). The **Loop** box is on.

12. Click **Play**.

    The view turns around the volume. The red line moves on the scrub bar. The cut stays.

![Two pictures of the Flight recorder. Before: empty. After: the turntable, with seven markers on the scrub bar.](img/08/t3-timeline-ba.png)

*Before and after: the turntable.*

13. Click **Stop**.

    The playback stops.

NOTE: Turntable switches **Loop** on. The playback starts again at the end until you click **Stop**.

### Part C: Make your own keyframes

14. Click the rewind button **|<**.

    The playhead goes to 0 s. The view goes back to the first view.

15. Click **Clear**.

    The timeline has no keyframes.

16. Click **Add key**.

    The program stores the view as a keyframe at 0.00 s.

17. Drag with the left button in the 3D view.

    The volume turns.

18. Click **Add key**.

    The program adds a keyframe 1 second after the first. The timeline has 2 keyframes.

19. Hold `Shift`. Drag the top face of the box down.

    The cut becomes deeper.

20. Click **Add key**.

    The program adds a third keyframe at 2.00 s. The timeline shows 2.00 s and 61 frames.

![The Flight recorder with three keyframes. Nine pointers show the controls.](img/08/t3-timeline-keys-annot.png)

*The Flight recorder with three keyframes.*

| No. | Control | Function |
|---|---|---|
| 1 | **Play** / **Stop** | Starts and stops the playback. |
| 2 | **\|<** | Goes to the start. |
| 3 | **fps** | Frames for each second. |
| 4 | **Loop** | Plays the animation again at the end. |
| 5 | Scrub bar | Click it to move the playhead. The markers are the keyframes. |
| 6 | **Add key** | Stores the view as a keyframe. |
| 7 | **Turntable** | Makes one full turn. It replaces all keyframes. |
| 8 | **Export movie** | Opens the **Export** window. |
| 9 | **Clear** | Deletes all keyframes. |

NOTE: When the playhead is on a keyframe, **Add key** puts the new keyframe 1 second after the last one. To use other times, click the scrub bar first. Then click **Add key**. You can also drag a marker.

21. Click the middle of the scrub bar.

    The playhead moves to about 1.25 s. The 3D view shows a view between two keyframes.

22. Click the rewind button **|<**. Click **Play**.

    The view turns and the cut moves in.

23. Click **Stop**.

    The playback stops.

### Part D: Export the movie

24. Click **Export movie**.

    The program shows the **Export** window. **Movie** is selected.

![The Export window. Five pointers show the movie type, the size buttons, the movie quality and the Choose file and start button.](img/08/t3-export-window-annot.png)

*The Export window.*

| No. | Control | Function |
|---|---|---|
| 1 | **Movie** | The movie type. |
| 2 | **1280x720** | Sets the size of the picture. |
| 3 | **Movie quality** | A high value gives a better picture and a larger file. |
| 4 | **Choose file and start...** | Opens the Windows window for the file name. |

25. Click **1280x720**.

    The size changes to 1280 px x 720 px.

26. Leave **Movie quality** at 90, or drag the slider.

    The window shows the number of frames and the length, for example 61 frames, 2.0 s.

27. Click **Choose file and start...**.

    Windows shows a window with the title **Export movie**. The file name is `rvox.mp4`.

28. In the Windows window, check that the file type is **MP4 movie (H.264)**.

    The file name ends with `.mp4`.

29. Keep the name `rvox.mp4`. Choose a folder. Click **Save**.

    The program renders the movie. The status bar shows the progress.

30. Wait for the message **Export finished**.

    The message has the buttons **Play in web browser**, **Show in folder** and **Close**.

31. Click **Play in web browser**.

    Your web browser opens a page that plays the movie. The movie plays again and again.

NOTE: The Windows window also offers the file type **AVI movie (Motion JPEG)**. A web browser does not play AVI files. Use MP4 for the web browser.

NOTE: A tour script cannot use the Windows file window. For this reason the video does not show steps 27 to 31. The pictures below come from the command `rvox turntable`. This command makes the same type of movie without a window.

![Three frames of the finished movie, at 0 s, 2 s and 4 s. The specimen turns inside the container.](img/08/t3-result-frames.png)

*Three frames of a turntable movie, made on the command line.*

**Check your result**

- The movie file is in your folder. It has the name `rvox.mp4`.
- The movie shows the specimen turn. In your own camera path the cut moves in at the end.
- The web browser plays the movie.

**Where to read more**

[Flight recorder](04-flight-recorder-and-export.md#flight) -
[Turntable](04-flight-recorder-and-export.md#flight.turntable) -
[Play](04-flight-recorder-and-export.md#flight.play) -
[Loop](04-flight-recorder-and-export.md#flight.loop) -
[Add key](04-flight-recorder-and-export.md#flight.add-key) -
[Export movie](04-flight-recorder-and-export.md#flight.export-movie) -
[Size](04-flight-recorder-and-export.md#export.size) -
[Movie quality](04-flight-recorder-and-export.md#export.quality) -
[Choose file and export](04-flight-recorder-and-export.md#export.go) -
[Play in web browser](04-flight-recorder-and-export.md#export.done.play) -
[Presets](03-transfer-function.md#tf.presets) -
[Carving](02-3d-view.md#viewport.carve)

---

<a id="see-also"></a>
## See also

- [Get started](01-get-started.md#dataset)
- [3D view](02-3d-view.md#viewport)
- [Transfer function](03-transfer-function.md#tf)
- [Flight recorder and export](04-flight-recorder-and-export.md#flight)
- [Slice view](05-slice-view.md#slice)
- [Measure](06-measure.md#measure)
- [Menus and tools](07-menus-and-tools.md#menu)
