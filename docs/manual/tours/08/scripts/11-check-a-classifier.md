# Tutorial 11: Check a classifier

Length target: 4:40 (at most 5:00). The waits of the draft tour add up to about 3:45. Data: project `particle_study`, `specimen_03` to `specimen_05`. Tour: `../11-check-a-classifier.tour`.

## What this tutorial is going to discuss

A classifier always gives an answer, also a wrong one. This tutorial shows four ways to judge it. The honest check is the important one: it tests the classifier on voxels that it did not learn from.

Opening card, 8 seconds. The title is the name of the tutorial. The lines are:

- Compare the prediction with the scan
- See where the classifier is not sure
- Why one number reads too high, and what the honest check does
- Test the classifier on another region

## Before you start

State at the start: a copy of the project after Tutorial 9 (not kept). Watch tutorial 9 first.

## Scenes

Points such as (0.36, 0.32) are fractions of the slice image, or of the 3D view.

| No. | Action | Caption on the screen | The viewer must see | Seconds |
|---|---|---|---|---|
| 1 | Before the recording: slice 60, zoomed, **Advanced** of Train open. | Every voxel gets a class. How good is that? | The coloured slice. | 7 |
| 2 | Click **Wipe line**. | First: click Wipe line. Left is scan, right is prediction. | Scan left, prediction right. | 8 |
| 3 | Drag the round handle. | Drag the handle. At each spot: hair or particle? | The line moves over the hairs. | 12 |
| 4 | **Wipe line** off, **Uncertainty** on. | Second: Uncertainty. Strong yellow means the program is unsure. | Yellow outlines. | 11 |
| 5 | No action. | Edges are always unsure. Whole objects in yellow need strokes. | No change. | 7 |
| 6 | **Uncertainty** off. Highlight **Out-of-bag check**. | Third, numbers. The out-of-bag check reads too high. | 100 % right. | 8 |
| 7 | No action. | It tests voxels next to the ones it learned from. (then) Neighbours are almost equal, so the test is easy. | No change. | 10 |
| 8 | Open step **3 Check**. | Open step 3, Check: the honest check. | The step Check. | 5 |
| 9 | Click **Check held-out strokes**. | Whole strokes are left out of training, then classified. | A table and warnings. | 9 |
| 10 | Highlight the Particle row and recall. | Recall: of the painted particle voxels, the share found. | Recall 97 %. | 8 |
| 11 | Highlight precision. | Precision: of the voxels called Particle, the share right. | Precision 72 %. | 8 |
| 12 | Highlight the table of answers. | The lower table shows which class takes which voxels. | Specimen voxels called Particle. | 7 |
| 13 | Highlight a warning. | A warning says when too few strokes are behind a number. | Too few strokes. | 7 |
| 14 | Open the project line, click `specimen_04`. Back to **2 Train**, slice 251. | Fourth, and best: a region where it learned nothing. | The slice of the second region. | 14 |
| 15 | **Paint**, radius 1.0, fourteen strokes. | Paint some strokes here. They are the right answers. | Strokes of four classes. | 19 |
| 16 | Highlight the warning about the strokes. | These strokes test only. Keep Live update off. | **The classifier does not include the latest strokes...** | 7 |
| 17 | Click `specimen_03`, step **3 Check**, choose `specimen_04`, **Score on this scan**. | Back on the first region, open Check. (then) Choose specimen_04 and click Score on this scan. | A score. | 20 |
| 18 | Highlight the result. | A score on a region that it never saw. | 95 % right. | 6 |
| 19 | No action. | Paint test strokes at difficult places too. | No change. | 6 |
| 20 | Open `specimen_05`. | The third region is a thin sheet. (then) A warning says that its grey values differ. (then) The region holds no thick wall. The scan is the same. | The amber warning about grey values. | 20 |
| 21 | Click **All scans**. | A warning is not proof. Find the reason, then look. | The column **Grey values**. | 10 |

## Closing card

7 seconds. Title: "Look at the picture, then at the honest check, then at another region." Second line: "Next: Tutorial 12, Use the neighbours"

## Numbers

"From the last recording" means the 0.3.0 videos. Read each number again in the new take.

| What | Value | Mark |
|---|---|---|
| Out-of-bag | 100 % | from the last recording |
| Held-out strokes | 96 % right; Particle recall 97 %, precision 72 % | from the last recording |
| Score on specimen_04 | 95 % right | from the last recording |
| Grey values | same (9 %) for specimen_04, differs (38 %) for specimen_05 | from the last recording |

## Notes for the recorder

- The numbers follow from the strokes of Tutorial 9. They can all change.
- No caption states a number. The highlights name numbers of the last recording: change them after the trial.
- Run it on a copy of the project: the test strokes on `specimen_04` must not reach Tutorial 14.
- The tour has 5 UNVERIFIED comments. `../RECORDING.md` lists them.
