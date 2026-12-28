# Tutorial 5: Make an analysis project

Length: 2:43 minutes by the scenes, 3:03 minutes as recorded. Data: `specimen_03`, `specimen_04`, `specimen_05`. Trial tour: `trial/05.tour`.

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
| 1 | The empty start window. | You want to count small particles on a specimen. For that you make an analysis project. | The start window. | 7 |
| 2 | No action. | A project holds scans, their groups, the classifiers and the results. It does not copy or change a scan. | No change. | 9 |
| 3 | Click **Project**, then **New project...**. | Click Project, then New project. | The window **New analysis project** with three scans in the list. | 5 |
| 4 | Click **Name**. Type `particle_study`. Click **Folder**. Type a folder. | Type a name. Choose a folder for the project files. | Both fields are filled. | 9 |
| 5 | Highlight **Add scans...** and the list. | Click Add scans and select the scan folders. Here three scans are in the list. | specimen_03, specimen_04 and specimen_05, 6.68 µm. | 8 |
| 6 | No action. | These are three regions of one real scan, at full resolution: 6.68 µm for each voxel. | No change. | 8 |
| 7 | Highlight the title **Can these scans show what you want to count?**. | Now the important question: can these scans show the particles that you want to count? | The resolution table. | 8 |
| 8 | Click the diameter field. Type `20`. Press `Enter`. | Type the diameter of the smallest particle. Try 20 µm first. | **Too coarse** in all three rows. 3 voxels across. | 7 |
| 9 | Point at the first picture below the table. | A particle of 20 µm is only 3 voxels wide here. It is a few grey squares, like noise. | The three pictures. | 8 |
| 10 | Type `60` in the field. Press `Enter`. | Type 60. Now 9 voxels lie across the particle. The first row says Good. | **Good** in the first row. | 7 |
| 11 | Type `40` in the field. Press `Enter`. | Many of our particles are smaller. Type 40: 6 voxels, and the answer is Count only. | **Count only: touching objects and sizes are not reliable** in the first row. | 9 |
| 12 | Highlight the first row. | Count only is a warning. You can count such particles, but do not trust their sizes. | The first row. | 8 |
| 13 | Highlight the row x2. | Load step 2 keeps each second voxel. Then 3 voxels are left: too coarse. Keep load step 1. | **Too coarse** in the row x2. | 9 |
| 14 | Highlight the formula. | The rule: diameter divided by voxel size and load step. Below 4 voxels, do not count. | 40 ÷ (6.68 × 1) = 6. | 8 |
| 15 | Click **Planned specimens in each group**. Type `1, 1`. | Type how many specimens you plan for each group. One and one is too few. | An amber warning: a result below 0.05 is impossible. | 9 |
| 16 | Type `6, 6` in place of it. | With 6 and 6 a test can give a small p-value. Plan this before you scan. | The warning is gone. | 8 |
| 17 | Click **Create project**. | Click Create project. | The tab **Datasets** with three rows. | 4 |
| 18 | Highlight the table, then the project tree at the left. | The Datasets tab shows the state of each scan. The tree at the left opens a scan with a click. | Three rows, **6 across**, no result. | 10 |
| 19 | Highlight the marks **L**, **S**, **R** in the tree. | L: you painted. S: there is a result. R: you reviewed the count. | The legend. | 7 |

## Closing card

7 seconds. Title: "You know if your scans can show your particles, and you have a project." Second line: "Next: Tutorial 6, Train a classifier"

## Numbers and settings

| What | Value |
|---|---|
| Name | particle_study |
| Diameters | 20 µm, 60 µm, then 40 µm. The project keeps 40 µm. |
| Planned specimens | `1, 1`, then `6, 6` |

## Notes for the recorder

- `RVOX_ANALYSIS_ADD_SCAN` puts the three scans into the list before the video starts: the file window cannot be recorded.
- The window and the section **Project** show the full folder of the project. Use a neutral folder.
- The window becomes taller when the warning shows. The controls below it move.
- The recording tour is `../05-analysis-project.tour`. The captions are at the bottom; only scene 17 has its
  caption at the top, because the button **Create project** is low in the window.
- The section **Project** is closed from scene 18 on.
- The last value must be 40: Tutorials 6 to 10 use the limits that come from it.
