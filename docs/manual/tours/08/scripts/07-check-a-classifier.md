# Tutorial 7: Check a classifier

Length: 3:14 minutes. Data: project `my_study`, version 1 of Tutorial 6. Trial tour: `trial/07.tour`.

## What this tutorial shows

Opening card, 8 seconds. The title is the name of the tutorial. The lines are:

- Compare the prediction with the scan
- See where the classifier is not sure
- Read the out-of-bag check and the honest check
- Test the classifier on another scan

## Before you start

Do Tutorial 6 first. Classifier version 1 is saved.

## Scenes

Points such as (0.36, 0.32) are fractions of the slice image, or of the 3D view. The captions are final.

| No. | Action | Caption on the screen | Wait until you see | Seconds |
|---|---|---|---|---|
| 1 | Before the recording: specimen_01, slice 220, prediction on, sections **Slice view** and **Measure** closed. | The classifier gives a class to each voxel. How good is it? There are four ways to look. | The coloured slice. | 8 |
| 2 | Click **Wipe line**. | First: click Wipe line. Left of the line is the scan, right of it is the prediction. | A vertical line with a round handle. | 8 |
| 3 | Drag the handle to (0.75, 0.93), then to (0.20, 0.93). | Drag the round handle. Compare the edges with the picture below. | The line moves over the specimen. | 10 |
| 4 | Click **Wipe line**. Click **Uncertainty**. | Second: click Uncertainty. Strong colour means that the classifier is not sure. | Yellow lines at the borders between the classes. | 9 |
| 5 | No action. | Borders are always uncertain. A large uncertain area inside a material needs more strokes. | No change. | 8 |
| 6 | Click **Uncertainty** to turn it off. Close the section **Classifier**. Highlight **Out-of-bag check**. | Third: the numbers. The out-of-bag check says 98 % right. This number is too high. | **98 % right**. | 9 |
| 7 | No action. | It tests voxels next to the ones it learned from. Neighbours are almost equal, so the test is too easy. | No change. | 10 |
| 8 | Click **Check held-out strokes**. | Click Check held-out strokes. This check leaves out whole strokes and then tests them. | **Held-out strokes: 88 % right**, a table and a warning. | 9 |
| 9 | Highlight the line **Held-out strokes: 88 % right**. | Now it is 88 %. This is closer to the truth. | The line. | 7 |
| 10 | Highlight the row **Dense** of the table. | Recall of Dense is 58 %: of the voxels painted as Dense, 58 % got the class Dense. | Dense: recall 58 %, precision 93 %. | 10 |
| 11 | Highlight the warning. | The warning says why: Dense has only 2 strokes. Without one of them, half of the examples are gone. | **Dense: too few for a sure number (2 strokes).** | 10 |
| 12 | No action. | What to do: paint 3 strokes or more of each class, at different places. | No change. | 7 |
| 13 | Open the section **Classifier**. Click specimen_02 in the tree. Set slice 200. | Fourth, and best: open another scan. The classifier learned nothing from it. | The slice of specimen_02 in three colours. | 10 |
| 14 | No action. | The colours fit here too. The two scans have the same grey scale. This is necessary. | No change. | 8 |
| 15 | Turn on **Paint**. Paint 2 strokes of Dense, 3 of Soft, 2 of Background. | To get a number, paint some strokes here. They are the right answers for the test. | The strokes. | 14 |
| 15b | Highlight the warning below the save button. | These strokes are for the test only, so leave Live update off. | **The classifier does not include the latest strokes. Turn on Live update to train it.** | 7 |
| 16 | Click specimen_01 in the tree. Close **Classifier**. Click the list **choose a scan**, then **specimen_02**. | Go back to the first scan. Choose specimen_02 in the list. | **specimen_02** in the list. | 8 |
| 17 | Click **Score on this scan**. | Click Score on this scan. | **specimen_02: 100 % right**, two warnings. | 7 |
| 18 | Highlight the result. | 100 % sounds perfect. But these strokes were in the middle of each material, so they were easy. | The table. | 9 |
| 19 | No action. | A number is only as good as the strokes behind it. Paint test strokes at difficult places too. | No change. | 8 |
| 20 | Click the tab **Datasets**. Highlight **Grey values**. | The column Grey values compares the scans. Here it says same. A warning shows when they differ. | **same (8 %)** for specimen_02. | 10 |

## Closing card

7 seconds. Title: "Look at the picture first, then at the honest check, then at another scan." Second line: "Next: Tutorial 8, The prediction in 3D"

## Numbers and settings

| What | Value |
|---|---|
| Results that must show | out-of-bag 98 %; held-out strokes 88 %; Dense recall 58 %; specimen_02 100 %; grey values same (8 %) |
| Strokes on specimen_02, slice 200, radius 5.0 | Dense (0.45, 0.70) to (0.55, 0.85); (0.42, 0.80) to (0.50, 0.76). Soft (0.12, 0.45) to (0.17, 0.62); (0.30, 0.22) to (0.42, 0.26); (0.33, 0.50) to (0.42, 0.52). Background (0.75, 0.35) to (0.85, 0.55); (0.03, 0.05) to (0.10, 0.05) |

## Notes for the recorder

- Recording tour: `07-check-a-classifier.tour`. The video has 3:52 minutes.
- The numbers follow from the strokes of Tutorial 6. When a take of Tutorial 6 has other strokes, read the numbers again and change the captions.
- The two Dense strokes on specimen_02 touch each other, so the program counts 1 stroke.
- Scene 8: keep the section **Classifier** closed. Then the whole result table is in the window.
- The save button and the warning are above **Honest check**. With **Classifier** open, the check buttons are at the lower edge of the panel.
- Scene 15 paints with **Live update** off, so the warning of scene 15b shows. That is correct: the classifier must not learn from the test strokes.
- Scenes 15, 15b, 17, 18 and 19 have the caption at the top: the things that they talk about are low in the window.
- Close the section **Project** on the tab **Datasets**: it shows the folder.
