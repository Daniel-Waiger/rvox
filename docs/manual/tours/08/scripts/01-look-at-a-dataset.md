# Tutorial 1: Look at a dataset

Length: 2:31 minutes. Data: `specimen_01`. Trial tour: `trial/01.tour`.

## What this tutorial shows

Opening card, 8 seconds. The title is the name of the tutorial. The lines are:

- Open a dataset and read its size
- Turn, move and zoom the 3D view
- Choose a render mode, a preset and a window
- Cut into the volume
- Look at slices in three planes

## Before you start

You need a folder with the slices of a scan. The example folder has 439 slices.

## Scenes

Points such as (0.36, 0.32) are fractions of the slice image, or of the 3D view. The captions are final.

| No. | Action | Caption on the screen | Wait until you see | Seconds |
|---|---|---|---|---|
| 1 | Click **File**. Highlight **Open folder...**. Close the menu, then open the dataset with the tour command `open`. | Click File, then Open folder. Choose the folder that holds the slices. | The menu is open, then closed. | 6 |
| 2 | No action. | The example is a real scan at a quarter of its resolution: 14.17 µm for each voxel, not 3.54 µm. | The 3D view shows a grey block in a box. The status bar says **Loaded specimen_01_rec**. | 8 |
| 3 | Highlight **Dimensions**, then **Voxel size** in the section **Dataset**. | Read the Dataset section. Voxel size is the edge of one voxel. Sizes in µm depend on it. | **Dimensions** 712 x 712 x 439 voxels, **Voxel size** 14.17 µm. | 8 |
| 4 | Click the header **Dataset**. | Click the header of a section to close it. | The other sections move up. | 4 |
| 5 | Left drag in the 3D view, then right drag, then turn the wheel 3 notches. | Left drag turns the volume. Right drag moves it. The wheel zooms. | The volume turns, moves and becomes larger. | 9 |
| 6 | Double-click the 3D view. | Double-click the view to fit the volume again. | The whole box is visible. | 5 |
| 7 | Click the **Mode** list (**Composite**), then **Max intensity (MIP)**. | Click the Mode list. Max intensity shows the brightest voxel on each line of sight. | The specimen is white and transparent, as on an X-ray picture. | 8 |
| 8 | Click the list again, then **Composite**. | Choose Composite again. It uses colour, opacity and light. | The grey block is back. | 5 |
| 9 | Click the header **Render** to close it. Click **Presets**, then **Hot metal**. | Click Presets, then Hot metal. A preset sets colour and opacity for each grey value. | The specimen is yellow and orange, with a red haze around it. | 7 |
| 10 | Click the first **Window** field of **Transfer function** (it shows 1). Type `30`. Press `Enter`. | The haze is the container and noise. Click the first Window value, type 30, press Enter. | The haze is gone. The specimen stands free. | 9 |
| 11 | No action. | The window hides grey values. It does not change the data. | No change. | 5 |
| 12 | Click the header **Transfer function** to close it. Click **Bottom** in the section **Camera**. | Click Bottom in the Camera section for a view from below. | The view from below. | 6 |
| 13 | Click **Iso**. Click the header **Clipping**. | Click Iso. Then open the Clipping section. | The box in the standard view. The three clipping lines show 0.000 and 1.000. | 6 |
| 14 | Hold `Shift`. Drag the top face from the point (0.5, 0.4) to (0.5, 0.6) of the 3D view. Release. | Hold Shift and drag the top face of the box down. This cuts into the volume. | The inside of the specimen is visible. **Z** max is about 0.4. | 8 |
| 15 | Highlight the **Z (slices)** line. | The bright yellow part inside is denser. The Clipping section shows the position of the cut. | The dense structure is yellow. | 7 |
| 16 | Click **Reset box**. | Click Reset box to remove the cut. | The whole specimen is back. | 4 |
| 17 | Click the tab **Slice view**. | Click Slice view. It shows one flat slice of the volume. | Slice XY 219. | 6 |
| 18 | Turn the wheel 8 notches towards you over the slice image. Then drag the **Slice** slider to the left. | Turn the wheel to change the slice. Drag the slider to go further. | The slice number changes. | 7 |
| 19 | Click **XZ**. | XZ is another direction through the same volume. | A slice in the XZ plane. | 5 |
| 20 | Click **Ortho**. | Ortho shows the three directions together. | Three panes and the read-out **Crosshair**. | 5 |
| 21 | Drag in the XY pane from (0.35, 0.5) to (0.6, 0.4). | Drag in one pane. The other two panes follow the crosshair. | The other panes change while the pointer moves. | 8 |

## Closing card

7 seconds. Title: "You can open a dataset, turn it, cut it, and look at its slices." Second line: "Next: Tutorial 2, Measure a structure"

## Numbers and settings

| What | Value |
|---|---|
| Window, lower value | 30 of 255 (the same as 0.12 in the section **Render**) |
| Preset | **Hot metal** |
| Cut | `Shift` + drag in the view **Iso**, from (0.5, 0.4) to (0.5, 0.6) |

## Notes for the recorder

- `Shift` + drag does not cut in the view **Bottom**: the face points to the viewer. Click **Iso** first.
- The first **Window** field is `text[1]:"1"` while the section **Render** is closed.
