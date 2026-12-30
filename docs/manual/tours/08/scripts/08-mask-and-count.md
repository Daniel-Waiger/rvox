# Tutorial 8: Mask: threshold and count

Length: 2:25. Data: project `particle_study`, `specimen_05`. Tour: `../08-mask-and-count.tour`.

## What this tutorial is going to discuss

Step 1 is optional, but look at it first. A mask keeps the voxels of some grey values. All later steps then skip the other voxels. When the grey value alone finds your objects, you can count them here, with no classifier.

Opening card, 12 seconds. The title is the name of the tutorial. The lines are:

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
| 1 | Before the recording: `specimen_05`, slice 47, step **1 Mask** open, **Log scale** on. | Step 1, Mask, keeps only the voxels of some grey values. | The slice with the kept voxels in colour. | 5 |
| 2 | No action. | Do it first: later steps skip all voxels outside it. (then) The work is faster, and the air cannot confuse it. | No change. | 10 |
| 3 | Point at the histogram. | The histogram counts the voxels of each grey value. | A hump for the air and a long tail (log scale). | 6 |
| 4 | No action. | The program first uses Otsu, which splits two groups. | The method **Otsu** and the white line. | 5 |
| 5 | Point at the kept share. | The percentage says how much of the scan is kept. | 1.3 %. | 5 |
| 6 | Click **Use as mask**. | This keeps the sheet and leaves the air out. Click Use as mask. | **In use:** Otsu, from 74. | 7 |
| 7 | Click **Show in 3D**, then again. | Show in 3D: blue is what the mask keeps. | The whole sheet in blue. | 10 |
| 8 | Open step **2 Train**. | Train and predict now work only inside this mask. | The closed step Mask shows one line; **Only inside the mask** is on. | 8 |
| 9 | Back to step **1 Mask**, **Clear mask**, method **2 levels**. | Back in Mask, a mask can also count objects. Clear this one first. (then) Other methods suit other histograms. Try 2 levels. | Two limits; class 3 is kept. | 16 |
| 10 | Drag the white line to the right. | Or drag the white line. The colour follows at once. | **Manual**; only the bright spots stay coloured. | 9 |
| 11 | Point at the coloured spots. | Now the bright particles are kept, but not the sheet. | Three coloured spots on the sheet. | 5 |
| 12 | Highlight **For each scan**. | For each scan: run the method again, or reuse numbers. | **Method again** / **Same numbers**. | 6 |
| 13 | Open **Advanced**, set **Remove specks under** 20. | Advanced: remove specks under 20 voxels. This slice has none. | The value 20. | 8 |
| 14 | Click **Count these objects**. | Click Count these objects. This needs no classifier. | Step **4 Count** opens with a number. | 8 |
| 15 | Set the second limit to 90. | Set the size limits: 28 to 90 µm. | 67 becomes 61. | 7 |
| 16 | Highlight the lines below the number. | 61 is too high. 36 of them are an estimate from 10 large objects. (then) The program calls them clumps. Most are one large particle. | 10 clumps give 36 of the 61. | 12 |
| 17 | **Advanced**, clear **Clump rule**. | So open Advanced and clear Clump rule. (then) Now it is 35. Each object counts one time. | The number of objects. | 14 |
| 18 | No action. | Look at the doubtful objects in Review before you save. (then) This way works only when grey value alone separates your objects. (then) When other bright things join in, train a classifier. | No change. | 15 |

## Closing card

8.6 seconds. Title: "A mask limits the work. Where grey values are enough, it also counts." Second line: "Next: Tutorial 9, Train a classifier"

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
