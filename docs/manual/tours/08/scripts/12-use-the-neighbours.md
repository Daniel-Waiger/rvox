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
| 6 | No action. | No new training. A run over the scan takes about a fifth longer. (then) Tiny objects can vanish, narrow gaps can close. Compare with Off first. | No change. | 10 |
| 7 | Choose **Second pass**, click **Train now**. | Second pass also learns from the surroundings of each voxel. (then) It can help when two things look alike but sit differently. Click Train now. | The hairs run together. | 16 |
| 8 | Step **3 Check**, **Check held-out strokes**. | Run the honest check again. (then) Again 97 percent. But a warning shows. (then) The second pass changed 14 percent of this slice. (then) Only 1 of 1496 checked voxels changed like this. The score cannot judge it. | 97 % right, and a warning. | 33 |
| 9 | Click the bar of **3 Check** two times. | The closed step says it too: changed, not checked. | The line of the closed step. | 11 |
| 10 | Tick **Show changed voxels**. | Click Show changed voxels. Green places were Background and are now Hair. (then) They are the dark gaps between the hairs. So this change is wrong. | Bright green between the hairs. | 14 |
| 11 | **Paint here**, radius 1.0, key `3`, three strokes in wide gaps. | The cure: click Paint here, and press 3 for Background. (then) Paint three gaps, where the classes meet. | The brush is on; three strokes of Background. | 14 |
| 12 | Clear **Show changed voxels**, **Train now**. | Hide the green and click Train now. (then) Better, but near the wall they still touch. | Many hairs are apart; near the wall they still touch. | 9 |
| 13 | Five strokes in narrow gaps, **Train now**. | Paint five short strokes in the narrow gaps too. (then) Train again. Now most hairs are separate. | Most hairs are separate; a few still touch. | 20 |
| 14 | Slice 160. | On slice 160 we painted nothing. Most hairs are separate there too. | Mostly separate hairs on a slice without strokes. | 6 |
| 15 | Slice 60, step **3 Check**, **Check held-out strokes**. | Back on slice 60, run the check again. (then) Still 97 percent. The warning about changed voxels is gone. (then) One warning stays: too few Particle strokes for a sure number. | 97 % right again, no warning. | 29 |
| 16 | Slice 90. | And no warning tells you every mistake. (then) On slice 90, a dark rim beside the walls is still Hair. | A dark rim beside the walls has the class Hair. | 9 |
| 17 | Step **2 Train**, **Off**. | Compare with Off: here some wall voxels are called Particle. | Yellow spots in the wall. | 10 |
| 18 | No action. | The price of the second pass: twice the run time, and more card memory. | No change. | 5 |

## Closing card

8.1 seconds. Title: "Read the warning, look at the slice, and paint where the classes meet." Second line: "Next: Tutorial 13, The prediction in 3D"

## Numbers

| What | Value | Where it was read |
|---|---|---|
| Held-out strokes, neighbours off | 97 % right | the step **3 Check**, scene 3 |
| Held-out strokes, second pass | 97 % right | scene 8 |
| Changed by the second pass | 14 % of slice 60 (Background to Hair 13 %); 1 of 1 496 checked voxels changed like this; about 8.5 % of the scan | the step **3 Check**, scene 8 |
| After 3 Background strokes | 1.7 % of slice 60 changed, not checked; hairs near the wall still touch | the line of the closed step **3 Check**, scene 12 |
| After 8 Background strokes, share | 0.7 % of slice 60; about 0.5 % of the scan | the step **3 Check**, scene 15 |
| After 8 Background strokes | 97 % right, no warning | scene 15 |
| Run time | about 1.2 times (smooth), about 2 times (second pass) | the line below the list; measured on synthetic data |

## Notes for the recorder

- It does not use the classifier of Tutorial 9. `make.sh` makes one with fewer strokes (`../prepare/12-few-strokes.tour`).
- The tour fails when the warning does not show in the trap, or is still there after the cure.
- Say only what the slices show: most hairs are separate after the cure, a few still touch. The warning goes away before the picture is right everywhere.
- With **Off**, some voxels of the wall on slice 90 are Particle; with the second pass they are not. Both call the end of the hollow Hair.
- Do not save the classifier.
