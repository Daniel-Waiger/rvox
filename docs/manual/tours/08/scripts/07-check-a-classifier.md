# Tutorial 7: Check a classifier

Length: 3:33 minutes by the scenes, 4:23 minutes as recorded. Data: project `particle_study`, version 1 of Tutorial 6. Trial tour: `trial/07.tour`.

## What this tutorial shows

Opening card, 8 seconds. The title is the name of the tutorial. The lines are:

- Compare the prediction with the scan
- See where the classifier is not sure
- Read the out-of-bag check and the honest check
- Test the classifier on another region

## Before you start

Do Tutorial 6 first. Classifier version 1 is saved.

## Scenes

Points such as (0.36, 0.32) are fractions of the slice image, or of the 3D view. The captions are final.

| No. | Action | Caption on the screen | Wait until you see | Seconds |
|---|---|---|---|---|
| 1 | Before the recording: specimen_03, slice 60, zoom 5 notches at (0.50, 0.42), sections **Slice view** and **Measure** closed. | The classifier gives a class to each voxel. How good is it? There are four ways to look. | The coloured slice. | 8 |
| 2 | Click **Wipe line**. | First: click Wipe line. Left of the line is the scan, right of it is the prediction. | A vertical line with a round handle. | 8 |
| 3 | Drag the handle to (0.62, 0.88), then to (0.42, 0.88). | Drag the round handle. Look at each spot: is it a hair or a particle? | The line moves over the hairs. | 10 |
| 4 | Click **Wipe line**. Click **Uncertainty**. | Second: click Uncertainty. Strong yellow means that the classifier is not sure. | Yellow outlines around the hairs and the wall. | 9 |
| 5 | No action. | Outlines are always uncertain. A hair or a particle that is yellow all over needs more strokes. | No change. | 8 |
| 6 | Click **Uncertainty** to turn it off. Close the section **Classifier**. Highlight **Out-of-bag check**. | Third: the numbers. The out-of-bag check says 100 % right. This is too good to be true. | **100 % right**. | 9 |
| 7 | No action. | It tests voxels next to the ones it learned from. Neighbours are almost equal, so the test is too easy. | No change. | 9 |
| 8 | Click **Check held-out strokes**. | Click Check held-out strokes. This check leaves out whole strokes and then tests them. | **Held-out strokes: 96 % right**, a table and two warnings. | 9 |
| 9 | Highlight the row **Particle**. | Look at the class Particle. Recall 97 %: of the voxels painted as Particle, 97 % got this class. | Particle: recall 97 %, precision 72 %. | 10 |
| 10 | Highlight the precision of Particle. | Precision 72 %: of the voxels that the program calls Particle, only 72 % were painted as Particle. | 72 %. | 10 |
| 11 | Highlight the number 24 in the row **Specimen** of the lower table. | The lower table says why: 24 voxels of the specimen wall got the class Particle. | Row Specimen, column Particle: 24. | 9 |
| 12 | Highlight the warnings. | The warnings say that two classes have only 2 strokes. Three or more give a surer number. | **Particle: too few for a sure number (2 strokes).** | 9 |
| 13 | Open the section **Classifier**. Click specimen_04 in the tree. Set slice 251. | Fourth, and best: another region, where the classifier learned nothing. | The slice of specimen_04 in four colours. Four yellow particles. | 9 |
| 14 | Turn on **Paint**, radius 1.0. Paint 4 strokes of Particle, 3 of Specimen, 3 of Background, 4 of Hair. | To get a number, paint some strokes here. They are the right answers for the test. | 14 strokes. | 18 |
| 15 | Highlight the warning below the save button. | These strokes are for the test only, so leave Live update off. | **The classifier does not include the latest strokes. Turn on Live update to train it.** | 7 |
| 16 | Click specimen_03 in the tree. Close **Classifier**. Click the list **choose a scan**, then **specimen_04**. Click **Score on this scan**. | Go back to the first region. (Then:) Choose specimen_04 in the list and click Score on this scan. | **specimen_04: 95 % right**. | 11 |
| 17 | Highlight the row **Particle**. | 95 % on a region that it never saw. For Particle: recall 94 %, precision 100 %. | Particle: 94 % and 100 %. | 9 |
| 18 | No action. | A number is only as good as the strokes behind it. Paint test strokes at difficult places too. | No change. | 8 |
| 19 | Open **Classifier**. Click specimen_05 in the tree. | The third region is a thin sheet. (Then:) An amber line says that its grey values differ by 38 %. | The slice shows one thin line. The amber warning. | 10 |
| 20 | No action. | Here the scan is the same, but the region holds no thick wall. The warning compares the materials. | No change. | 9 |
| 21 | Click the tab **Datasets**. Highlight **Grey values**. | So a warning is not proof. Look for the reason, then look at the prediction. | **same (9 %)** for specimen_04, **differs (38 %)** for specimen_05. | 9 |

## Closing card

7 seconds. Title: "Look at the picture first, then at the honest check, then at another region." Second line: "Next: Tutorial 8, The prediction in 3D"

## Numbers and settings

| What | Value |
|---|---|
| Results that must show | out-of-bag 100 %; held-out strokes 96 %; Particle recall 97 %, precision 72 %; specimen_04 95 %, Particle 94 % and 100 %; grey values same (9 %) and differs (38 %) |
| Strokes on specimen_04, slice 251, radius 1.0 | All 14 strokes are in `trial/07.tour` |

## Notes for the recorder

- The numbers follow from the strokes of Tutorial 6.
- The recording tour is `../07-check-a-classifier.tour`. Scenes 16 and 19 show their caption in two parts,
  so that the click in the project tree stays visible.
- Scenes 2, 3, 14 to 20 have the caption at the top: the handle of the wipe line, the strokes and the
  amber lines are low in the window.
- Keep the section **Classifier** closed while a result table shows. Then the whole table is in the window.
- The scene with the 14 strokes paints with **Live update** off, so the warning shows. That is correct.
- Put the caption at the top when it talks about something low in the window.
- specimen_04 opens with the whole slice in the pane: no zoom is necessary.
