# Tutorial 12: Use the neighbours

Length: 2:55. Data: project `particle_study`, `specimen_03`. Tour: `../12-use-the-neighbours.tour`.

## What this tutorial is going to discuss

A classifier looks at one voxel at a time. Two switches let it use the voxels around. **Smooth the result** takes out single wrong voxels. **Second pass** learns again, and sees the first answers around each voxel. The video shows a good score with a bad picture, and then the cure: strokes where the classes meet.

Opening card, 12 seconds. The title is the name of the tutorial. The lines are:

- Remove speckle with Smooth the result
- Learn from the surroundings with Second pass
- See a good score with a bad picture
- Cure it with strokes where the classes meet

## Before you start

State at the start: the project after Tutorial 7, with a classifier of few strokes that `make.sh` makes (not kept). Watch tutorial 11 first.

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

| What | Value | Where it was read |
|---|---|---|
| Held-out strokes, neighbours off | 97 % right | the step **3 Check**, scene 3 |
| Held-out strokes, second pass | 97 % right, although the hairs run together | scene 12 |
| Held-out strokes, second pass after 8 Background strokes | 97 % right | scene 18 |
| Run time | about 1.2 times (smooth), about 2 times (second pass) | the line below the list; measured on synthetic data |

## Notes for the recorder

- It does not use the classifier of Tutorial 9. `make.sh` makes one with fewer strokes (`../prepare/12-few-strokes.tour`).
- Say only what the slices show: most hairs are separate after the cure, a few still touch.
- With **Off**, some voxels of the wall on slice 90 are Particle; with the second pass they are not. Both call the end of the hollow Hair.
- Do not save the classifier.
