# Tutorial 14: Count with a classifier

Length: 3:56. Data: project `particle_study`, `specimen_03`. Tour: `../14-count-with-a-classifier.tour`.

## What this tutorial is going to discuss

Step 4, **Count**, makes objects from the voxels of one class. A count is not an answer yet. The limits decide which objects count, and you must look at what was missed.

Opening card, 11.5 seconds. The title is the name of the tutorial. The lines are:

- Count the particles of the whole region
- What the size and shape limits do
- Why small particles are missed
- Compare with a list of marked particles

## Before you start

State at the start: the project after Tutorial 9. Watch tutorial 9 first.

## Scenes

Points such as (0.36, 0.32) are fractions of the slice image, or of the 3D view.

| No. | Action | Caption on the screen | The viewer must see | Seconds |
|---|---|---|---|---|
| 1 | Before the recording: step **4 Count**, view set. | How many particles are there? Guess before the program counts. | The grey hairs. | 6 |
| 2 | Highlight **Count the class**. | Count the class sets which voxels are the objects. | **Particle**. | 5 |
| 3 | Open the list, choose **Particle**. | Open the list and choose Particle. | The four classes. | 10 |
| 4 | Click **Count from the classifier result**. | Count from the classifier result. Each voxel gets a class. (then) Then touching Particle voxels become one object. | The number. | 12 |
| 5 | Point at **Found by the program** and **Rejected**. | Many objects were found, and many were rejected by limits. | Two numbers. | 8 |
| 6 | Point at the histogram. | Between the white lines, an object is one particle. A larger one is a clump. (then) The limits come from the 40 µm of the project. | Bars between the two white lines. | 12 |
| 7 | Set the second limit to 90. | Some particles are larger. Set the second limit to 90. (then) Some clumps are now single particles, so the number falls. | A new number. | 16 |
| 8 | Open **Advanced**, then **Shape limits**. | Shape limits reject objects that are long or not round. (then) A piece of a hair is long and thin. | Two histograms. | 17 |
| 9 | Fold them. Step **2 Train**, slice 57, zoom. | Is anything missed? Look at a small particle on a slice. | A small spot with a pale core. | 12 |
| 10 | Point at the spot. | Only its core is Particle. The edge got Hair. (then) So the object is too small, and the limit rejects it. | A yellow core with a green edge. | 12 |
| 11 | **Paint**, brush small, two whole small particles. | Paint two whole small particles. So far it saw large ones. | Two new marks. | 17 |
| 12 | Click **Train now**, slice 57. | Click Train now. It trains one time, without Live update. | The whole spot is yellow. | 11 |
| 13 | **Save as v2**, step **4 Count**, count again. | Save version 2, then count again. | A new number. | 11 |
| 14 | Highlight the lines below the number. | Version 2 also finds more tiny specks. The size limit rejects them. | More objects found, more rejected. | 7 |
| 15 | Highlight the number, point at clumps in 3D. | Now the clumps. The program counts a large object as several particles. (then) This violet ball is one large particle, but it counts as several. | A violet ball. | 13 |
| 16 | **Advanced**, clear **Clump rule**. | Our particles differ in size. Open Advanced and clear Clump rule. (then) Now each object counts one time: 48. | The number of objects. | 18 |
| 17 | No action. | A tool marked the clear particles, not a person: 42. (then) A second look gave 53. Some spots are doubtful. | No change. | 10 |
| 18 | No action. | We compared the places: 38 of the 42 are in the count. (then) The other four are too long or too small for the limits. | No change. | 11 |
| 19 | Click **Save result**. | A count is a draft until you click Save result. | The step line says saved. | 9 |

## Closing card

8.4 seconds. Title: "Compare the places of the objects, not only the numbers." Second line: "Next: Tutorial 15, Count all scans and review"

## Numbers

| What | Value | Where it was read |
|---|---|---|
| Version 1, 28 to 50 µm, then 28 to 90 µm | 74, then 70; 252 found, 209 rejected | the step **4 Count**, scenes 4 to 7 |
| Version 2 with the clump rule | 69; 701 found, 653 rejected; 30 of the 69 come from 9 clumps | scenes 13 to 15 |
| Version 2 without the clump rule | 48 | scene 16 |
| Marked particles | 42 clear; 53 in a second look (`../reference/specimen_03.csv`) | the list |
| Marked particles in the count | 38 of 42; 3 of the others are too long, 1 is too small | the places in the saved table, compared with the list |

## Notes for the recorder

- The new strokes also give more tiny specks. The video says so.
- The clump rule is off when the result is saved, so Tutorials 15 and 17 count without it.
- Keep the project after this tutorial (`after14`).
