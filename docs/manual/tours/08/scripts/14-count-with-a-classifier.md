# Tutorial 14: Count with a classifier

Length target: 4:30 (at most 5:00). The waits of the draft tour add up to about 3:21. Data: project `particle_study`, `specimen_03`. Tour: `../14-count-with-a-classifier.tour`.

## What this tutorial is going to discuss

Step 4, **Count**, makes objects from the voxels of one class. A count is not an answer yet. The limits decide which objects count, and you must look at what was missed.

Opening card, 8 seconds. The title is the name of the tutorial. The lines are:

- Count the particles of the whole region
- What the size and shape limits do
- Why small particles are missed
- Check against a list of marked particles

## Before you start

State at the start: the project after Tutorial 9. Watch tutorial 9 first.

## Scenes

Points such as (0.36, 0.32) are fractions of the slice image, or of the 3D view.

| No. | Action | Caption on the screen | The viewer must see | Seconds |
|---|---|---|---|---|
| 1 | Before the recording: step **4 Count**, view set. | How many particles are there? Guess before the program counts. | The grey hairs. | 6 |
| 2 | Highlight **Count the class**. | Count the class sets which voxels are the objects. | **Particle**. | 5 |
| 3 | Open the list, choose **Particle**. | Open the list and choose Particle. | The four classes. | 9 |
| 4 | Click **Count from the classifier result**. | Count from the classifier result. Each voxel gets a class. (then) Then touching Particle voxels become one object. | The number. | 12 |
| 5 | Point at **Found by the program** and **Rejected**. | Many objects were found, and many were rejected by limits. | Two numbers. | 8 |
| 6 | Point at the histogram. | An object counts when its size lies between the white lines. (then) The limits come from the 40 µm of the project. | Bars between the two white lines. | 13 |
| 7 | Set the second limit to 90. | Some particles are larger. Set the second limit to 90. | A new number. | 10 |
| 8 | Open **Advanced**, then **Shape limits**. | Shape limits reject objects that are long or not round. (then) A piece of a hair is long and thin. | Two histograms. | 15 |
| 9 | Fold them. Step **2 Train**, slice 57, zoom. | Is anything missed? Look at a small particle on a slice. | A small spot with a pale core. | 10 |
| 10 | Point at the spot. | Only its core is Particle. The edge got Hair. (then) So the object is too small, and the limit rejects it. | A yellow core with a green edge. | 12 |
| 11 | **Paint**, brush small, two whole small particles. | Paint two whole small particles. So far it saw large ones. | Two new marks. | 12 |
| 12 | Click **Train now**, slice 57. | Click Train now. It trains one time, without Live update. | The whole spot is yellow. | 10 |
| 13 | **Save as v2**, step **4 Count**, count again. | Save version 2, then count again. | A new number. | 12 |
| 14 | Highlight the number. | The number changed only a little. Is the count better? | The count. | 7 |
| 15 | Highlight the lines below the number. | Look at the parts: single objects, and clumps. | **In n clumps**. | 8 |
| 16 | Point at clumps in 3D. | A clump is a large object, counted as several particles. | No change. | 9 |
| 17 | No action. | A tool marked the clear particles, not a person: 42. (then) A second look gave 53. Some spots are doubtful. | No change. | 12 |
| 18 | No action. | Compare the places of the objects, not only the numbers. | No change. | 7 |
| 19 | Click **Save result**. | A count is a draft until you click Save result. | The step line says saved. | 8 |

## Closing card

7 seconds. Title: "The same number does not mean the same objects. Look at them." Second line: "Next: Tutorial 15, Count all scans and review"

## Numbers

"From the last recording" means the 0.3.0 videos. Read each number again in the new take.

| What | Value | Mark |
|---|---|---|
| Count with version 1, limits from the project / second limit 90 | 69, then 62 | from the last recording |
| Found and rejected, version 1 | 260 and 221 | from the last recording |
| Count with version 2 | 67 | from the last recording |
| Marked particles | 42 clear; 53 in a second look (`reference/specimen_03.csv`) | from the last recording |
| Marked particles found by each version | 30 and 38 of 42 | to measure |

## Notes for the recorder

- All counts change when a stroke paints another voxel. The captions state only the marked numbers, which do not change.
- Highlights replace the old captions with counts. Add the counts to the captions only after the trial.
- Keep the project after this tutorial (`after14`).
- The tour has 4 UNVERIFIED comments. `../RECORDING.md` lists them.
