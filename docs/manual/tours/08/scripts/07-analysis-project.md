# Tutorial 7: Make an analysis project

Length target: 3:10 (at most 5:00). The waits of the draft tour add up to about 3:03. Data: `specimen_03`, `specimen_04`, `specimen_05`. Tour: `../07-analysis-project.tour`.

## What this tutorial is going to discuss

The tab **Analysis** counts objects and compares groups. It works in six numbered steps. Before the first step you make a project, and you check that your scans can show your objects.

Opening card, 8 seconds. The title is the name of the tutorial. The lines are:

- What a project is and when you need one
- The six steps of the Analysis tab
- Check if a scan can show your objects
- Plan the number of specimens

## Before you start

State at the start: no project; the three scans are in `RVOX_ANALYSIS_ADD_SCAN`. Watch tutorial 1 first.

## Scenes

Points such as (0.36, 0.32) are fractions of the slice image, or of the 3D view.

| No. | Action | Caption on the screen | The viewer must see | Seconds |
|---|---|---|---|---|
| 1 | Click the tab **Analysis**. | To count objects in many scans, open the Analysis tab. | The start page. | 5 |
| 2 | Highlight the three buttons. | Without a project you can try the steps on one scan. (then) A project keeps your scans, groups, classifiers and results. | The start page. | 10 |
| 3 | No action. | A project never copies or changes a scan. | No change. | 5 |
| 4 | Click **New project...**. | Click New project. | The window **New analysis project** with three scans. | 6 |
| 5 | Type the name and the folder. | Type a name. Choose a folder for the project files. | Both fields filled. | 10 |
| 6 | Highlight **Add scans...** and the list. | Add scans lists the scan folders. Here three are listed. | Three scans. | 8 |
| 7 | No action. | These are three regions of one real scan. (then) Each voxel is 6.68 µm wide, at full resolution. | No change. | 8 |
| 8 | Highlight the question above the table. | Can these scans show the particles that you want? | The resolution table. | 7 |
| 9 | Type 20 in the diameter field. | Type the smallest particle diameter. Try 20 µm first. | **Too coarse** in all rows. | 9 |
| 10 | Point at the first small picture. | Three voxels across: the particle looks like noise. | A few grey squares. | 8 |
| 11 | Type 60. | Type 60. Nine voxels lie across, and the answer is Good. | **Good**. | 9 |
| 12 | Type 40. | Our particles are smaller. Type 40: six voxels. | **Count only**. | 10 |
| 13 | Highlight the verdict. | Count only means: count them, but do not trust sizes. | The first row. | 7 |
| 14 | Highlight the formula. | Diameter divided by voxel size. Below four, do not count. | 40 ÷ (6.68 × 1) = 6. | 8 |
| 15 | Type `1, 1` in **Planned specimens**. | Type your planned specimens per group. One each is too few. | An amber warning. | 10 |
| 16 | Type `6, 6`. | With six each, a test can give a small p-value. (then) Plan this before you scan the specimens. | No warning. | 12 |
| 17 | Click **Create project**. | Click Create project. | The table **All scans**. | 7 |
| 18 | No action. | All scans shows each scan and its state. | The table with three rows and the project line. | 5 |
| 19 | Highlight the project line and the marks. | The project line opens a scan with one click. (then) L: painted. S: has a result. R: reviewed. | The legend **L**, **S**, **R**. | 11 |
| 20 | Click the project line to fold it, then point at the six steps. | Then follow the steps: Mask, Train, Check, Count, Review, Compare. | The steps 1 to 6. | 12 |

## Closing card

7 seconds. Title: "You know if your scans can show your particles, and you have a project." Second line: "Next: Tutorial 8, Mask and count"

## Numbers

"From the last recording" means the 0.3.0 videos. Read each number again in the new take.

| What | Value | Mark |
|---|---|---|
| Name | particle_study |  |
| Diameters | 20, 60, then 40 µm; the project keeps 40 | from the last recording |
| Planned specimens | `1, 1`, then `6, 6` | from the last recording |
| Voxels across at 40 µm | 6 | from the last recording |

## Notes for the recorder

- `RVOX_ANALYSIS_ADD_SCAN` puts the three scans into the list: the file window cannot be recorded.
- The window shows the full folder of the project. Use the neutral work folder.
- The last diameter must be 40: the later tutorials use the limits that come from it.
- Keep the project after this tutorial (`after07`).
- The tour has 2 UNVERIFIED comments. `../RECORDING.md` lists them.
