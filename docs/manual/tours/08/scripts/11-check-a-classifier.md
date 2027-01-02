# Tutorial 11: Check a classifier

Length: 4:12. Data: project `particle_study`, `specimen_03` to `specimen_05`. Tour: `../11-check-a-classifier.tour`.

## What this tutorial is going to discuss

A classifier always gives an answer, also a wrong one. This tutorial shows four ways to judge it. The honest check is the important one: it tests the classifier on voxels that it did not learn from.

Opening card, 13 seconds. The title is the name of the tutorial. The lines are:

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
| 1 | Before the recording: slice 60, **Advanced** of Train open. | Every voxel gets a class. How good is that? | The coloured slice. | 7 |
| 2 | Click **Wipe line**. | First: click Wipe line. Left is scan, right is prediction. | Scan left, prediction right. | 9 |
| 3 | Drag the round handle. | Drag the handle. At each spot: hair or particle? | The line moves over the hairs. | 14 |
| 4 | **Wipe line** off, **Uncertainty** on. | Second: Uncertainty. Strong yellow means the program is unsure. | Yellow outlines. | 12 |
| 5 | No action. | Edges are always unsure. Whole objects in yellow need strokes. | No change. | 7 |
| 6 | **Uncertainty** off. Highlight **Out-of-bag check**. | Third, numbers. The out-of-bag check reads too high. | 100 % right. | 9 |
| 7 | No action. | It tests voxels next to the ones it learned from. (then) Neighbours are almost equal, so the test is easy. | No change. | 10 |
| 8 | Open step **3 Check**. | Open step 3, Check: the honest check. | The step Check. | 6 |
| 9 | Click **Check held-out strokes**. | Whole strokes are left out of training, then classified. | A table and warnings. | 9 |
| 10 | Highlight the Particle row and recall. | Recall: of the painted particle voxels, the share found. | Recall 86 %. | 8 |
| 11 | Highlight precision. | Precision: of the voxels called Particle, the share right. | Precision 72 %. | 8 |
| 12 | Highlight the table of answers. | The lower table shows which class takes which voxels. (then) It tests only voxels that you painted. Elsewhere, look yourself. | Specimen voxels called Particle. | 13 |
| 13 | Highlight a warning. | A warning says when too few strokes or voxels are behind a number. | Too few strokes. | 7 |
| 14 | Open the project line, click `specimen_04`. Back to **2 Train**, slice 251. | Fourth, and best: a region where it learned nothing. | The slice of the second region. | 14 |
| 15 | **Paint**, radius 1.0, fifteen strokes. | Hide the prediction, so that it does not lead you. (then) Paint some strokes here. They are the right answers. | Strokes of four classes. | 45 |
| 16 | Highlight the warning about the strokes. | These strokes only test. Keep Live update off, and ignore this warning. | **The classifier does not include the latest strokes...** | 11 |
| 17 | Click `specimen_03`, step **3 Check**, choose `specimen_04`, **Score on this scan**. | Back on the first region, open Check. (then) Choose specimen_04 and click Score on this scan. | A score. | 18 |
| 18 | Highlight the result. | 99 percent on a region it never saw, but on strokes at easy places. | 99 % right. | 6 |
| 19 | No action. | But few particle voxels: read the warning. Paint at difficult places too. | No change. | 7 |
| 20 | Open `specimen_05`. | The third region is a thin sheet. (then) A warning says that its grey values differ. (then) Look at the slice: almost the whole sheet is called Hair. (then) The classifier never saw a sheet. Paint Specimen here before you trust it. | The amber warning about grey values. | 28 |
| 21 | Click **All scans**. | All scans shows this warning for each scan. Always look at the slices too. | The column **Grey values**. | 10 |

## Closing card

7.3 seconds. Title: "Look at the picture, then at the honest check, then at another region." Second line: "Next: Tutorial 12, Use the neighbours"

## Numbers

| What | Value | Where it was read |
|---|---|---|
| Out-of-bag | 100 % | the step **2 Train** |
| Held-out strokes | 98 % right; Particle: recall 86 %, precision 72 %, from 73 voxels | the step **3 Check** |
| Score on `specimen_04` | 99 % right on 717 voxels, 48 of them Particle | the step **3 Check** |
| Grey values | same (9 %) for `specimen_04`, differs (38 %) for `specimen_05` | the table **All scans** |

## Notes for the recorder

- Hide the prediction before you paint the test strokes. Else the painter follows its colours.
- The score is good, but the third region shows that the classifier fails on a sheet: almost the whole sheet is Hair. Do not leave this out.
- Run it on a copy of the project: the test strokes on `specimen_04` must not reach Tutorial 14.
