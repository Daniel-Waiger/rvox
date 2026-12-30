# Tutorial 1: Look at a dataset

Length: 2:55. Data: `specimen_01`. Tour: `../01-look-at-a-dataset.tour`.

## What this tutorial is going to discuss

At the first start the program offers settings for the computer. Then the window has three tabs. This tutorial uses the first two, **3D view** and **Slices**, to look at one scan. You change only the picture. The data on the disk stays the same.

Opening card, 15.5 seconds. The title is the name of the tutorial. The lines are:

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
| 1 | Open **File**, highlight **Open folder...**, close the menu, then open the dataset with `open`. | Click File, then Open folder. (then) A file window opens, not shown here. Choose the folder with the slices. | The menu, then the specimen in the 3D view. | 11 |
| 2 | No action. | This is a copy of a real scan, at a quarter of its resolution. (then) The program loads all voxels of this copy. Each is 14.17 µm wide. | The grey block in a box. The status bar names the dataset. | 13 |
| 3 | Highlight the three tabs. | Three tabs: 3D view, Slices and Analysis. | **3D view**, **Slices**, **Analysis**. | 6 |
| 4 | Highlight **Dimensions** and **Voxel size** in **Dataset**. | Read the Dataset section. All sizes in µm use the voxel size. | The numbers of the scan. | 7 |
| 5 | Click the bar of **Dataset**. | Click the coloured bar of a section to fold it. | The sections below move up. | 6 |
| 6 | Left drag, right drag, wheel. | Left drag turns the volume. Right drag moves it. The wheel zooms. | The volume turns, moves and grows. | 10 |
| 7 | Double-click the 3D view. | Double-click the view to fit the volume again. | The whole box is in view again. | 5 |
| 8 | Open the list **Mode** and choose **Max intensity (MIP)**. | Choose Max intensity: the brightest voxel on each line of sight. | A transparent, white specimen. | 8 |
| 9 | Choose **Composite** again. | Choose Composite again. It uses colour, opacity and light. | The grey block is back. | 5 |
| 10 | Fold **Render**. In **Colours**, open **Preset** and choose **Hot metal**. | In Colours, a preset sets colour and opacity for each grey value. | Orange specimen with a red haze. | 8 |
| 11 | Click the first **Window** field of **Colours**, type 30, press `Enter`. | The haze is the container and noise. Set the Window start to 30. | The haze is gone. | 7 |
| 12 | No action. | The window hides grey values. It does not change the data. | No change. | 5 |
| 13 | Fold **Colours**. Open **Camera**, click **Bottom**. | Open the Camera section. Click Bottom for a view from below. | The view from below. | 7 |
| 14 | Click **Iso**. Open **Clipping**. | Click Iso. Then open the Clipping section. | The standard view and the three clipping ranges. | 5 |
| 15 | `Shift` + drag the top face of the box down. | Hold Shift and drag the top face down. This cuts in. | The inside of the specimen. | 9 |
| 16 | Highlight **Z (slices)**. | A dense part shows bright. Clipping shows where the cut is. | The dense structure in yellow. | 6 |
| 17 | Click **Reset box**. | Click Reset box to remove the cut. | The whole specimen. | 4 |
| 18 | Click the tab **Slices**. | Click Slices. It shows one flat slice of the volume. | One flat slice. | 6 |
| 19 | Wheel 8 notches, then drag the **Slice** slider. | Turn the wheel to change the slice. The slider goes further. | The slice number changes. | 10 |
| 20 | Click **XZ**. | XZ is another direction through the same volume. | A slice in the XZ plane. | 5 |
| 21 | Click **Ortho**. | Ortho shows the three directions together. | Three panes. | 5 |
| 22 | Drag in the XY pane. | Drag in one pane. The other panes follow the crosshair. | The other panes follow the crosshair. | 9 |

## Closing card

8.5 seconds. Title: "You can open a dataset, turn it, cut it, and look at its slices." Second line: "Next: Tutorial 2, Find your way"

## Numbers

The numbers were read in the recording with 0.4.0. Read each one again in a new take.

| What | Value | Mark |
|---|---|---|
| Volume | 712 x 712 x 439 voxels, 14.17 µm | read in the take |
| Window, lower value | 30 of 255 | read in the take |
| Cut | `Shift` + drag in the view **Iso**, (0.5, 0.4) to (0.5, 0.6) of the picture; the top is then at 0.395 | read in the take |
| Threads that give a warning | 50 (the processor of the recording has 40) | depends on the computer |

## Notes for the recorder

- `make.sh` sets `RVOX_SYSTEM_CHECK=first`, so the program starts as on a new computer, with a cache of its own (`RVOX_CACHE_DIR`). The values in the window are those of the computer that records.
- `RVOX_OPEN_FOLDER` answers **Open folder...** without the folder window.
- The captions over the system check are smaller, so that they cover only the title of the window.
- `Shift` + drag does not cut in the view **Bottom**: the face points to the viewer. Click **Iso** first.
- The sections **Dataset**, **Render** and **Colours** are open at the start.
