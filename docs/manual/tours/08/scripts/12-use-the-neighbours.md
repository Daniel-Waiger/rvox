# Tutorial 12: Use the neighbours

Length: 2:55. Data: project `particle_study`, `specimen_03`. Tour: `../12-use-the-neighbours.tour`.

## What this tutorial is going to discuss

A classifier looks at one voxel at a time. Two switches let it use the voxels around. **Smooth the result** takes out single wrong voxels. **Second pass** learns again, and sees the first answers around each voxel.

Opening card, 12 seconds. The title is the name of the tutorial. The lines are:

- Remove speckle with Smooth the result
- Learn from the surroundings with Second pass
- See a good score with a bad picture
- Cure it with strokes where the classes meet

## Before you start

State at the start: a copy of the project after Tutorial 9 (not kept). Watch tutorial 11 first.

## Scenes

Points such as (0.36, 0.32) are fractions of the slice image, or of the 3D view.

| No. | Action | Caption on the screen | The viewer must see | Seconds |
|---|---|---|---|---|
| 1 | Before the recording: a classifier with few strokes, slice 60, zoomed on the hairs. | This lesson uses a classifier with fewer strokes than in Tutorial 9. (then) It judges each voxel on its own. | The prediction. | 8 |
| 2 | Point at the specks left of the middle. | Look left of the middle: small specks and ragged edges. | Small specks of Hair. | 5 |
| 3 | Click the step **3 Check**, **Check held-out strokes**. | First note the honest check with neighbours off. (then) 97 percent right. But a warning says: too few strokes for a sure number. | The score with neighbours off. | 16 |
| 4 | Back to **2 Train**, open **Use the neighbours**. | Now open the list Use the neighbours. | The list of four choices. | 8 |
| 5 | Choose **Smooth the result**. | Smooth the result: neighbours vote on each voxel. The specks go away. | The speckle is gone. | 8 |
| 6 | No action. | Large objects keep their shape. No new training. (then) Tiny objects can vanish. Compare with Off first. | Large objects keep their shape. | 10 |
| 7 | Open **Advanced**, point at the radius. | Under Advanced, the radius sets how far it looks. | **Smoothing radius (voxels)**. | 8 |
| 8 | No action. | A run over the scan takes about a fifth longer. | No change. | 5 |
| 9 | Choose **Second pass**. | Second pass also learns from the surroundings. | **not trained: click Train now**. | 7 |
| 10 | No action. | Use it when two things look alike but sit differently. (then) For example: a spot on a hair, or a hair end. | No change. | 10 |
| 11 | Click **Train now**. | Click Train now. Both passes are trained. | Training, then new colours. | 7 |
| 12 | Step **3 Check**, **Check held-out strokes**. | Run the honest check again and compare. (then) Again 97 percent. | 97 % right again. | 21 |
| 13 | Point between the hairs. | But look at the slice. The hairs now run together. (then) We painted no Background between the hairs. The check cannot show it. (then) So the second pass made the picture worse, with a good score. | The hairs run together into one green area. | 18 |
| 14 | Back to **2 Train**, **Paint** on, radius 1.0, key `3`, three strokes in wide gaps. | The cure: paint where the classes meet. (then) Press 3 and paint Background in three gaps between the hairs. | Three strokes of Background. | 14 |
| 15 | **Train now**. | Click Train now. Better, but near the wall they still touch. | Many hairs are apart; near the wall they still touch. | 8 |
| 16 | Five strokes in narrow gaps, **Train now**. | Paint five short strokes in the narrow gaps too. (then) Train again. Now most hairs are separate. | Most hairs are separate; a few still touch. | 20 |
| 17 | Slice 160. | On slice 160 we painted nothing. Most hairs are separate there too. | Mostly separate hairs on a slice without strokes. | 6 |
| 18 | Step **3 Check**, **Check held-out strokes**. | Check again: still 97 percent. The score did not show the change. (then) The check only knows the voxels that you painted. Look at the slices. | 97 % right again. | 22 |
| 19 | Back to **2 Train**, slice 90, then **Off**. | Slice 90 with the second pass: no yellow spots in the wall. (then) With Off, some wall voxels are called Particle. Here the switch helps. (then) Both still call the dark end of the hollow Hair. Paint Background there too. | Yellow spots in the wall with **Off**, none with the second pass. | 24 |
| 20 | No action. | The price: twice the run time, and more card memory. (then) Program versions before 0.4 cannot open such a classifier. | No change. | 10 |

## Closing card

8.1 seconds. Title: "Look at the slice, not only at the score. Paint where the classes meet." Second line: "Next: Tutorial 13, The prediction in 3D"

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
