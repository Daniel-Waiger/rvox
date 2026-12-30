# Tutorial 8: Mask: threshold and count

Length target: 3:45 (at most 5:00). The waits of the draft tour add up to about 2:22. Data: project `particle_study`, `specimen_05`. Tour: `../08-mask-and-count.tour`.

## What this tutorial is going to discuss

Step 1 is optional, but look at it first. A mask keeps the voxels of some grey values. All later steps then skip the other voxels. When the grey value alone finds your objects, you can count them here, with no classifier.

Opening card, 8 seconds. The title is the name of the tutorial. The lines are:

- Why the mask comes first
- Set a threshold with the histogram and the methods
- Use it as a mask
- Count objects without a classifier

## Before you start

State at the start: a copy of the project after Tutorial 7 (not kept). Watch tutorial 7 first.

## Scenes

Points such as (0.36, 0.32) are fractions of the slice image, or of the 3D view.

| No. | Action | Caption on the screen | The viewer must see | Seconds |
|---|---|---|---|---|
| 1 | Before the recording: `specimen_05`, step **1 Mask** open. | Step 1, Mask, keeps only the voxels of some grey values. | The slice with the kept voxels in colour. | 5 |
| 2 | No action. | Do it first: later steps skip all voxels outside it. (then) The work is faster, and the air cannot confuse it. | No change. | 10 |
| 3 | Point at the histogram. | The histogram counts the voxels of each grey value. | Two humps and a long tail. | 6 |
| 4 | No action. | The program first uses Otsu, which splits two groups. | The method **Otsu** and the white line. | 5 |
| 5 | Open **Method**, choose **2 levels**. | Other methods suit other histograms. Try 2 levels. | Two lines; three classes. | 7 |
| 6 | Point at the kept share. | The percentage says how much of the scan is kept. | The percentage. | 5 |
| 7 | Drag the white line to the right. | Or drag the white line. The colour follows at once. | **Manual**; only the bright spots stay coloured. | 8 |
| 8 | Point at the coloured spots. | Now only the bright particles are kept, not the sheet. | Small coloured spots on the sheet. | 6 |
| 9 | Highlight **For each scan**. | For each scan: run the method again, or reuse numbers. | **Method again** / **Same numbers**. | 6 |
| 10 | Open **Advanced**, set **Remove specks under** 20. | Advanced removes specks and fills holes in the mask. | Single voxels go away. | 9 |
| 11 | Click **Use as mask**. | Click Use as mask. The mask covers the whole scan. | **In use:** and the rule. | 6 |
| 12 | Click **Show in 3D**. | Show in 3D shows what the mask keeps. | The kept voxels in 3D. | 9 |
| 13 | Open step **2 Train**. | Train and predict now work only inside this mask. | The closed step Mask shows one line; **Only inside the mask** is on. | 8 |
| 14 | Back to step **1 Mask**, click **Clear mask**. | Back in Mask, Clear mask takes it away again. | No mask. | 7 |
| 15 | Click **Count these objects**. | Or count the kept voxels as objects, with no classifier. | Step **4 Count** opens with a number. | 8 |
| 16 | Set the limits 28 and 90. | Set the size limits: 28 to 90 µm. | The count changes. | 8 |
| 17 | Highlight the number. | Review and save work as for a classifier count. | The count. | 5 |
| 18 | No action. | This works when grey value alone separates your objects. (then) When other bright things join in, train a classifier. | No change. | 10 |

## Closing card

7 seconds. Title: "A mask limits the work. Where grey values are enough, it also counts." Second line: "Next: Tutorial 9, Train a classifier"

## Numbers

"From the last recording" means the 0.3.0 videos. Read each number again in the new take.

| What | Value | Mark |
|---|---|---|
| Manual limit | about 204 of 255 (lower window 0.8 in the old recording) | to measure |
| Kept share | shown under the method | to measure |
| Remove specks under | 20 voxels | to measure: choose a value that takes out noise and keeps particles |
| Count, limits 28 to 90 µm | compare with 36 clear marked particles of `specimen_05` | to measure |

## Notes for the recorder

- Run it on a copy of the project after Tutorial 7, and do not keep the copy: a mask writes a rule into the project.
- Do not click **Save result**.
- The captions of scenes 8 and 17 state no count. Add the measured count to scene 17 if it is stable.
- If the threshold cannot keep the particles without the sheet, say so in the video and count with **Between** or choose another region.
- The tour has 2 UNVERIFIED comments. `../RECORDING.md` lists them.
