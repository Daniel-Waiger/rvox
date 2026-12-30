# Tutorial 12: Use the neighbours

Length: 2:55. Data: project `particle_study`, `specimen_03`. Tour: `../12-use-the-neighbours.tour`.

## What this tutorial is going to discuss

A classifier looks at one voxel at a time. Two switches let it use the voxels around. **Smooth the result** takes out single wrong voxels. **Second pass** learns again, and sees the first answers around each voxel.

Opening card, 12 seconds. The title is the name of the tutorial. The lines are:

- Remove speckle with Smooth the result
- Learn from the surroundings with Second pass
- Compare the honest check of each choice
- Know what each one costs

## Before you start

State at the start: a copy of the project after Tutorial 9 (not kept). Watch tutorial 11 first.

## Scenes

Points such as (0.36, 0.32) are fractions of the slice image, or of the 3D view.

| No. | Action | Caption on the screen | The viewer must see | Seconds |
|---|---|---|---|---|
| 1 | Before the recording: slice 60, zoomed on the hairs. | The classifier judges each voxel on its own. | The prediction. | 6 |
| 2 | Point at single wrong voxels. | Look for single wrong voxels and thin specks. | Speckle. | 7 |
| 3 | Click the step **3 Check**, **Check held-out strokes**. | First note the honest check with neighbours off. (then) 97 percent right. For Particle, precision is 80 percent. | The score with neighbours off. | 16 |
| 4 | Back to **2 Train**, open **Use the neighbours**. | Now open the list Use the neighbours. | The list of four choices. | 8 |
| 5 | Choose **Smooth the result**. | Smooth the result: neighbours vote on each voxel. | The speckle is gone. | 7 |
| 6 | No action. | Large objects keep their shape. No new training. (then) Tiny objects can vanish. Compare with Off first. | Large objects keep their shape. | 10 |
| 7 | Open **Advanced**, point at the radius. | Under Advanced, the radius sets how far it looks. | **Smoothing radius (voxels)**. | 8 |
| 8 | No action. | A run over the scan takes about a fifth longer. | No change. | 5 |
| 9 | Choose **Second pass**. | Second pass also learns from the surroundings. | **not trained: click Train now**. | 7 |
| 10 | No action. | Use it when two things look alike but sit differently. (then) For example: a spot on a hair, or a hair end. | No change. | 10 |
| 11 | Click **Train now**. | Click Train now. Both passes are trained. | Training, then new colours. | 7 |
| 12 | Highlight the line **Second pass**. | This score comes from strokes that neither pass saw. | Its own score. | 6 |
| 13 | Step **3 Check**, **Check held-out strokes**. | Run the honest check again and compare. (then) Again 97 percent. Precision of Particle is now 100 percent. | 97 % right again; Particle precision 100 %. | 22 |
| 14 | Point between the hairs. | But look at the slice. The hairs now run together. (then) We painted no Background between the hairs. The check cannot show it. (then) So here the second pass makes the picture worse. | The hairs run together into one green area. | 18 |
| 15 | Back to **2 Train**. | Second pass doubles the run time and needs card memory. (then) Older program versions cannot open such a classifier. | The slice. | 12 |
| 16 | Choose **Off**. | Back to Off. Keep a switch only when it helps. | The first colours. | 9 |

## Closing card

8.5 seconds. Title: "Use a switch only when the honest check and your eyes agree." Second line: "Next: Tutorial 13, The prediction in 3D"

## Numbers

"From the last recording" means the 0.3.0 videos. Read each number again in the new take.

| What | Value | Mark |
|---|---|---|
| Score with neighbours off / smoothed / second pass | shown in step 3 Check | to measure |
| Run time | about 1.2 times (smooth), about 2 times (second pass) | from the manual (chapter 9, measured on synthetic data) |

## Notes for the recorder

- It is not known that either switch improves the count of this data. Measure first. If a switch does not help, say so in a caption: that is a result too.
- The second pass loads the other scans that have painted voxels. Allow time.
- The second pass needs about 5 to 10 GB of free graphics memory.
- Do not save the classifier. Run it on a copy of the project.
