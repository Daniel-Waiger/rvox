# Tutorial 1: Look at a dataset

Length target: 2:45 (at most 5:00). The waits of the draft tour add up to about 2:43. Data: `specimen_01`. Tour: `../01-look-at-a-dataset.tour`.

## What this tutorial is going to discuss

The window has three tabs. This tutorial uses the first two, **3D view** and **Slices**, to look at one scan. You change only the picture. The data on the disk stays the same.

Opening card, 8 seconds. The title is the name of the tutorial. The lines are:

- Open a dataset and read its size
- Turn, move and zoom the 3D view
- Choose a render mode, a preset and a window
- Cut into the volume
- Look at slices in three planes

## Before you start

State at the start: none (the program has just started). No tutorial comes before this one.

## Scenes

Points such as (0.36, 0.32) are fractions of the slice image, or of the 3D view.

| No. | Action | Caption on the screen | The viewer must see | Seconds |
|---|---|---|---|---|
| 1 | Open **File**, highlight **Open folder...**, close the menu, then open the dataset with `open`. | Click File, then Open folder. Choose the folder with the slices. | The menu, then the specimen in the 3D view. | 6 |
| 2 | No action. | This is a real scan, loaded at a quarter of its resolution. (then) Each voxel is 14.17 µm wide, not 3.54 µm. | The grey block in a box. The status bar names the dataset. | 10 |
| 3 | Highlight the three tabs. | Three tabs: 3D view, Slices and Analysis. | **3D view**, **Slices**, **Analysis**. | 6 |
| 4 | Highlight **Dimensions** and **Voxel size** in **Dataset**. | Read the Dataset section. All sizes in µm use the voxel size. | The numbers of the scan. | 7 |
| 5 | Click the bar of **Dataset**. | Click the coloured bar of a section to fold it. | The sections below move up. | 4 |
| 6 | Left drag, right drag, wheel. | Left drag turns the volume. Right drag moves it. The wheel zooms. | The volume turns, moves and grows. | 7 |
| 7 | Double-click the 3D view. | Double-click the view to fit the volume again. | The whole box is in view again. | 6 |
| 8 | Open the list **Mode** and choose **Max intensity (MIP)**. | Choose Max intensity: the brightest voxel on each line of sight. | A transparent, white specimen. | 9 |
| 9 | Choose **Composite** again. | Choose Composite again. It uses colour, opacity and light. | The grey block is back. | 6 |
| 10 | Fold **Render**. In **Colours**, open **Preset** and choose **Hot metal**. | In Colours, a preset sets colour and opacity for each grey value. | Orange specimen with a red haze. | 9 |
| 11 | Click the first **Window** field of **Colours**, type 30, press `Enter`. | The haze is the container and noise. Set the Window start to 30. | The haze is gone. | 8 |
| 12 | No action. | The window hides grey values. It does not change the data. | No change. | 5 |
| 13 | Fold **Colours**. Open **Camera**, click **Bottom**. | Open the Camera section. Click Bottom for a view from below. | The view from below. | 8 |
| 14 | Click **Iso**. Open **Clipping**. | Click Iso. Then open the Clipping section. | The standard view and the three clipping ranges. | 6 |
| 15 | `Shift` + drag the top face of the box down. | Hold Shift and drag the top face down. This cuts in. | The inside of the specimen. | 8 |
| 16 | Highlight **Z (slices)**. | A dense part shows bright. Clipping shows where the cut is. | The dense structure in yellow. | 6 |
| 17 | Click **Reset box**. | Click Reset box to remove the cut. | The whole specimen. | 5 |
| 18 | Click the tab **Slices**. | Click Slices. It shows one flat slice of the volume. | One flat slice. | 7 |
| 19 | Wheel 8 notches, then drag the **Slice** slider. | Turn the wheel to change the slice. The slider goes further. | The slice number changes. | 7 |
| 20 | Click **XZ**. | XZ is another direction through the same volume. | A slice in the XZ plane. | 6 |
| 21 | Click **Ortho**. | Ortho shows the three directions together. | Three panes. | 6 |
| 22 | Drag in the XY pane. | Drag in one pane. The other panes follow the crosshair. | The other panes follow the crosshair. | 8 |

## Closing card

7 seconds. Title: "You can open a dataset, turn it, cut it, and look at its slices." Second line: "Next: Tutorial 2, Find your way"

## Numbers

"From the last recording" means the 0.3.0 videos. Read each number again in the new take.

| What | Value | Mark |
|---|---|---|
| Volume | 712 x 712 x 439 voxels, 14.17 µm | from the last recording |
| Window, lower value | 30 of 255 | from the last recording |
| Cut | `Shift` + drag in the view **Iso**, (0.5, 0.4) to (0.5, 0.6) of the picture | to measure |

## Notes for the recorder

- `Shift` + drag does not cut in the view **Bottom**: the face points to the viewer. Click **Iso** first.
- The sections **Dataset**, **Render** and **Colours** are open at the start.
- The tour has 2 UNVERIFIED comments. `../RECORDING.md` lists them.
