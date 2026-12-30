# Tutorial 4: Cut out a part of a scan

Length target: 3:15 (at most 5:00). The waits of the draft tour add up to about 1:54. Data: `specimen_01`. Tour: `../04-cut-a-part.tour`.

## What this tutorial is going to discuss

A large scan is slow to work with, and often you need only one part. A crop region marks that part. The program saves it as a new scan, a substack. The original scan does not change.

Opening card, 8 seconds. The title is the name of the tutorial. The lines are:

- Mark a part with a box
- Turn it and look at the inside only
- Draw an outline
- Save the part as its own scan

## Before you start

State at the start: the specimen open on the **3D view** tab. Watch tutorial 1 first.

## Scenes

Points such as (0.36, 0.32) are fractions of the slice image, or of the 3D view.

| No. | Action | Caption on the screen | The viewer must see | Seconds |
|---|---|---|---|---|
| 1 | Open **Crop region**. | Open Crop region. It marks a part of the volume. | **Box**, **Cylinder**, **Freeform**. | 6 |
| 2 | No action. | Clipping changes the picture only. A crop region can be saved. | No change. | 5 |
| 3 | Click **Box**. | Click Box. A box with handles shows in the view. | A box with handles. | 5 |
| 4 | Click **Name**, type `part_a`. | Give the region a name. The new folder gets this name. | The name in the list. | 5 |
| 5 | Drag the square handle **x-max**, then **z-max**. | Drag a square to move one side of the box. | The box gets smaller. | 7 |
| 6 | Drag the round handle. | Drag the round handle to move the whole box. | The box moves. | 5 |
| 7 | Drag a ring knob. | Drag a coloured ring to turn the box. | The box turns. | 5 |
| 8 | Click **Only inside**. | Click Only inside to see what the program will save. | Only the voxels in the box. | 6 |
| 9 | Click **All**, then **Undo**. | Click All. Undo takes back the turn. | The box as before the turn. | 6 |
| 10 | View **Front**. Click **Freeform**, draw a line around a part. | Freeform: draw a line around the part that you want. | An outline becomes a second region. | 9 |
| 11 | Turn the view. | The outline goes through the whole volume, away from you. | The region goes through the whole volume. | 6 |
| 12 | Click the box in the list. | Click a region in the list to select it. | The box is selected. | 4 |
| 13 | Click **Save substack...**. | Click Save substack. The window shows the size. | The window with the size. | 5 |
| 14 | No action. | A scan loaded at reduced size offers full resolution here. | The window. | 5 |
| 15 | Click **Choose folder and save...**. | Choose a folder. The program makes a new folder there. | **Substack saved**. | 5 |
| 16 | Click **Open the substack**. | Click Open the substack. The part is now a scan. | The part as a scan. | 7 |
| 17 | Open **Dataset**. | Dimensions are smaller. The voxel size is the same. | Smaller dimensions, the same voxel size. | 8 |

## Closing card

7 seconds. Title: "You can cut out a part of a scan and open it as its own scan." Second line: "Next: Tutorial 5, Make a movie"

## Numbers

"From the last recording" means the 0.3.0 videos. Read each number again in the new take.

| What | Value | Mark |
|---|---|---|
| Size of the substack | shown in the window **Save substack** | to measure |
| Voxel size of the substack | 14.17 µm | from the manual and the data: to measure |

## Notes for the recorder

- `RVOX_CROP_EXPORT` names an empty folder that exists. The substack goes there without the folder window.
- The example scan is stored at reduced size on the disk and loads at step 1, so the window has no choice of resolution. Scene 14 only says that the choice exists. Do not reload at another step for it.
- **Add to the project** does not show: no project is open.
- The workshop text (`docs/workshop/walkthrough.md`, Part 2) teaches the same steps with a full-size scan.
- The tour has 4 UNVERIFIED comments. `../RECORDING.md` lists them.
