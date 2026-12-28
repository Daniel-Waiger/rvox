# Tutorial 5: Make an analysis project

Length: 2:27 minutes. Data: `specimen_01`, `specimen_02`. Trial tour: `trial/05.tour`.

## What this tutorial shows

Opening card, 8 seconds. The title is the name of the tutorial. The lines are:

- What a project is and when you need one
- Check if a scan can show your objects
- Plan the number of specimens
- Make the project

## Before you start

You need the folders of your scans. Reconstruct all of them with the same settings.

## Scenes

Points such as (0.36, 0.32) are fractions of the slice image, or of the 3D view. The captions are final.

| No. | Action | Caption on the screen | Wait until you see | Seconds |
|---|---|---|---|---|
| 1 | The empty start window. | A project holds many scans, their groups, the classifiers and the results. | The start window. | 7 |
| 2 | No action. | The scans stay where they are. RVox does not copy and does not change them. | No change. | 7 |
| 3 | Click **Project**, then **New project...**. | Click Project, then New project. | The window **New analysis project** with two scans in the list. | 5 |
| 4 | Click **Name**. Type `my_study`. Click **Folder**. Type a folder. | Type a name. Choose a folder for the project files. | Both fields are filled. | 9 |
| 5 | Highlight **Add scans...** and the list. | Click Add scans and select the scan folders. Here two scans are in the list. | specimen_01 and specimen_02, 14.17 µm. | 8 |
| 6 | Highlight the title **Can these scans show what you want to count?**. | Now the important question: can these scans show the objects that you want to count? | The resolution table. | 8 |
| 7 | Click the diameter field. Type `50`. Press `Enter`. | Type the diameter of the smallest object. Try 50 µm first. | **Too coarse** in all three rows. 3.5 voxels across. | 8 |
| 8 | Highlight the first picture below the table. | An object of 50 µm is only 3.5 voxels wide here. It is a few grey squares, like noise. | The three pictures. | 8 |
| 9 | Type `200` in the field. Press `Enter`. | Type 200. Now 14.1 voxels lie across the object. The first row says Good. | **Good**, **Count only**, **Too coarse**. | 8 |
| 10 | Highlight the rows x2 and x4. | Load step 2 keeps each second voxel. The same object then has 7.1 voxels: count only. | The rows x2 and x4. | 9 |
| 11 | Highlight the formula. | The rule: diameter divided by voxel size and load step. Below 4 voxels, do not count. | 200 ÷ (14.17 × 1) = 14.1. | 9 |
| 12 | Click **Planned specimens in each group**. Type `1, 1`. | Type how many specimens you plan for each group. One and one is too few. | An amber warning: a result below 0.05 is impossible. | 9 |
| 13 | No action. | With one specimen in a group you cannot see how much specimens differ from each other. | The warning. | 8 |
| 14 | Type `6, 6` in place of it. | With 6 and 6 a test can give a small p-value. Plan this before you scan. | The warning is gone. | 8 |
| 15 | Click **Create project**. | Click Create project. | The tab **Datasets** with two rows. | 4 |
| 16 | Highlight the table, then the project tree at the left. | The Datasets tab shows the state of each scan. The tree at the left opens a scan with a click. | Two rows, **14.1 across**, no result. | 10 |
| 17 | Highlight the marks **L**, **S**, **R** in the tree. | L: you painted. S: there is a result. R: you reviewed the count. | The legend. | 7 |

## Closing card

7 seconds. Title: "You know if your scans can show your objects, and you have a project." Second line: "Next: Tutorial 6, Train a classifier"

## Numbers and settings

| What | Value |
|---|---|
| Name | my_study |
| Diameters | 50 µm, then 200 µm |
| Planned specimens | `1, 1`, then `6, 6` |

## Notes for the recorder

- Recording tour: `05-analysis-project.tour`. The video has 2:41 minutes.
- `RVOX_ANALYSIS_ADD_SCAN` puts the two scans into the list before the video starts: the file window cannot be recorded.
- The window and the section **Project** show the full folder of the project. `make.sh` takes it from `RVOX_TUTORIAL_WORK`: use a neutral folder.
- The diameter field starts at 25 µm. The video types 50 first.
- Scene 8 points at the first of the three pictures (x1). The help id `project.new.picture` is one of them only.
- The window becomes taller when the warning shows. The controls below it move.
- The warning of scene 12 says: with 1 and 1 specimens a result below 0.05 is impossible.
