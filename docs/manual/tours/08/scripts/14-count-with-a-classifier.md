# Tutorial 9: Count with a classifier

Length: 3:56 minutes (recorded). Data: project `particle_study`, version 1 of Tutorial 6. Recording tour: `09-count-with-a-classifier.tour`.

## What this tutorial shows

Opening card, 8 seconds. The title is the name of the tutorial. The lines are:

- Count the particles of the whole region
- What the size and shape limits do
- Why small particles are missed
- Check against a list of marked particles

## Before you start

Do Tutorial 6 first. Classifier version 1 is saved.

## Scenes

Points such as (0.36, 0.32) are fractions of the slice image, or of the 3D view. The captions are final.

| No. | Action | Caption on the screen | Wait until you see | Seconds |
|---|---|---|---|---|
| 1 | Before the recording: specimen_03, tab **3D view**, view as in Tutorial 8, sections **Count** and **Review** open. | How many particles are there? Look and guess before the program counts. | The grey hairs. | 7 |
| 2 | Highlight the row **Count the class**. | Count the class sets which voxels are the objects. Check it before you count. | **Count the class**: Particle. | 6 |
| 3 | Click the list **Count the class**. Click **Particle**. | Open the list. It shows the classes of the classifier. Choose Particle, the class that you want to count. | The four classes; **Particle** is selected. | 9 |
| 4 | Click **Count from the classifier result**. Wait 2 s. | Click Count from the classifier result. Each voxel gets a class. Then touching Particle voxels become one object. | **69 particles**. | 11 |
| 5 | Highlight **Found by the program** and **Rejected**. | The program found 260 objects and rejected 221 of them. The limits decide which ones count. | 260 and 221. | 9 |
| 6 | Highlight the histogram and the two white lines. | An object counts from 28 to 50 µm. These limits come from the 40 µm of the project. | Amber bars between the white lines. | 10 |
| 7 | Click the second field of **One particle**. Type `90`. Press `Enter`. | Some of our particles are larger. Set the second limit to 90. | 28.0 to 90.0. **62 particles**. | 9 |
| 8 | Click **Shape limits**. Point at the two histograms. | Shape limits take out objects that are not round, or long and thin. A piece of a hair is long and thin. | **sphericity at least** 0.60, **elongation at most** 2.50. | 11 |
| 9 | Click **Shape limits** to close it. Click the tab **Slice view**. Slice 57, zoom 5 notches at (0.50, 0.42). | Is anything missed? Look at the small particle at the lower left of this slice. | A small spot with a pale core and a green edge. | 10 |
| 10 | Point at the spot. | Only its core got the class Particle. The edge got the class Hair. So the object is too small, and the limit rejects it. | No change. | 10 |
| 11 | Turn on **Paint**, radius 1.0. Click **Particle**. Paint the whole small particle. Set slice 160. Paint one more. | Paint Particle over two whole small particles. The program saw only large ones before. | 89 voxels of Particle. | 13 |
| 12 | Click **Train now**. Set slice 57. | Click Train now. It trains one time, without Live update. | The whole small spot is yellow. | 8 |
| 13 | Click **Save as v2**. Click the tab **3D view**. Click **Count from the classifier result**. Wait 2 s. | Save version 2 and count again. | **67 particles**, made with version 2. | 9 |
| 14 | Highlight the large number. | 62 before, 67 now. The number changed only a little. Is the count better? | 67. | 7 |
| 15 | Highlight the line **In 9 clumps**. | Look at the parts. Version 1 counted 39 objects. Version 2 counts 48. | **In 9 clumps**: 28 particles. | 9 |
| 16 | No action. | The other 19 come from clumps. The program thinks that a large object is many small ones. | No change. | 8 |
| 17 | No action. | A tool also marked the clear particles, from a list of bright spots: 42. A second look gave 53. | No change. | 10 |
| 18 | No action. | Two looks, two numbers: some small bright spots are doubtful. This is normal for real data. | No change. | 9 |
| 19 | No action. | Version 2 found 38 of the 42 clear ones. Version 1 found 30. Compare the places, not only the numbers. | No change. | 10 |
| 20 | Highlight the amber line **Draft, not saved**. Click **Save result**. | The count is a draft until you save it. Click Save result. | The mark **S** of the scan is green. | 9 |

## Closing card

7 seconds. Title: "The same number does not mean the same objects. Look at what was counted." Second line: "Next: Tutorial 10, Count all scans and review"

## Numbers and settings

| What | Value |
|---|---|
| Limits | 28 (from the project) and `90` µm |
| New strokes, radius 1.0 | slice 57: Particle (0.425, 0.710) to (0.431, 0.722); slice 160: Particle (0.486, 0.352) to (0.492, 0.366) |
| Results that must show | version 1: 69, then 62 (260 found, 221 rejected, 10 clumps with 33); version 2: 67 (876 found, 828 rejected, 9 clumps with 28) |
| Objects counted | version 1: 29 + 10 clumps = 39; version 2: 39 + 9 clumps = 48 |
| Marked particles | `reference/specimen_03.csv`: 42 clear; 53 in a second look |

## Notes for the recorder

- A count needs about 1 second. Nothing is cut.
- The histogram of the shape limits is low in the panel. Close **Review** or scroll.
- Say that a tool marked the particles. Do not call these marks the right answer.
- The colours of the objects show 1 to 2 seconds after the count.
- The captions of scenes 8, 13 and 20 are at the top, so that they do not cover the control. The pointer rests in the project panel: at the lower right it opens a tooltip.
