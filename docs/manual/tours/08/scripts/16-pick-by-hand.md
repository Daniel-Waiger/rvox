# Tutorial 16: Pick and count by hand

Length target: 3:20 (at most 5:00). The waits of the draft tour add up to about 2:55. Data: `specimen_05`. Tour: `../16-pick-by-hand.tour`.

## What this tutorial is going to discuss

For bright objects in one scan you need no training and no project. You find a view that shows only the objects, pick a few, and let the program find the others.

Opening card, 8 seconds. The title is the name of the tutorial. The lines are:

- Find a view that shows only the particles
- Try the analysis without a project
- Pick some particles, let the program find the others
- Set the size limits and correct the clumps

## Before you start

State at the start: no project; the scan open on the **3D view** tab. Watch tutorial 1 first.

## Scenes

Points such as (0.36, 0.32) are fractions of the slice image, or of the 3D view.

| No. | Action | Caption on the screen | The viewer must see | Seconds |
|---|---|---|---|---|
| 1 | Before the recording: the sheet on the **3D view** tab. | This thin sheet carries particles as bright spots. | The grey sheet. | 6 |
| 2 | **Mode** > **Max intensity (MIP)**. | Set Mode to Max intensity. The particles are white. | White spots. | 10 |
| 3 | **Mode** > **Isosurface**, lower window 204. | Set Isosurface. Then raise the first Window value to 204. | Small grey objects; the sheet is gone. | 14 |
| 4 | No action. | Only the brightest objects stay. No classifier is needed. | No change. | 7 |
| 5 | Tab **Analysis**, **Try on this scan, no project**, step **4 Count**. | Open Analysis and try on this scan, without a project. | The step Count. | 9 |
| 6 | Open **By hand**, click **Wand**. | Open By hand and click Wand. | The chip **Wand on**. | 7 |
| 7 | Click three particles. | Click three particles of a usual size. | **3 particles**. | 12 |
| 8 | **Find all like these**. | Find all like these searches for similar objects. | Many more objects. | 12 |
| 9 | Highlight **Found by the program**. | Many are very small. Hairs or noise: nobody can tell. | The number. | 8 |
| 10 | Limits 28 and 90. | Set the limits to 28 and 90 µm. | **In n clumps**. | 12 |
| 11 | Step **5 Review**, click a clump. | In Review, violet clumps are large single particles. | It is selected. | 9 |
| 12 | **It is one** ten times. | Look at each and click It is one. | No clump left. | 24 |
| 13 | Step **4 Count**, highlight the number. | A tool marked 36 clear ones here. Compare them. | The count. | 10 |
| 14 | No action. | Missed ones are mostly below the size limit. | No change. | 6 |
| 15 | No action. | Picking is fast for one scan. Many scans need a classifier. | No change. | 7 |
| 16 | Highlight **Export table...** and the grey **Save result**. | Without a project, export the table. Saving needs one. | A reason below it. | 8 |

## Closing card

7 seconds. Title: "You can count bright objects in one scan without training." Second line: "Next: Tutorial 17, Compare groups"

## Numbers

| What | Value | Where it was read |
|---|---|---|
| Window | first value 204 of 255 | the section **Colours** |
| After three picks | 5, because two picks are above the upper limit of 41.2 µm | the step **4 Count** |
| With 28 to 90 µm | 53; 31 of them come from 10 clumps | the step **4 Count** |
| Without the clump rule | 32 | the step **4 Count** |
| Marked particles in the count | 29 of 36; 6 of the others are too small, 1 is too long | the places in the table of a trial with the same picks, compared with `../reference/specimen_05.csv` |

## Notes for the recorder

- Pick particles of middle size.
- Leave **tolerance** at its start value.
