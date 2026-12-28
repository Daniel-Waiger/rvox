# Tutorial 11: Pick and count by hand

Length: 3:03 minutes (recorded). Data: `specimen_05`. Recording tour: `11-pick-by-hand.tour`.

## What this tutorial shows

Opening card, 8 seconds. The title is the name of the tutorial. The lines are:

- Find a view that shows only the particles
- Pick some particles with the wand
- Let the program find the others
- Set the size limits and correct the clumps

## Before you start

Do Tutorial 1 first. You need no project and no classifier.

## Scenes

Points such as (0.36, 0.32) are fractions of the slice image, or of the 3D view. The captions are final.

| No. | Action | Caption on the screen | Wait until you see | Seconds |
|---|---|---|---|---|
| 1 | Before the recording: `open`, `camera front`, `zoom 2.1`, window 0.25 to 1, all sections closed but **Render** and **Pick**. | This region is a thin sheet with veins. Particles sit on it as bright spots. | The grey sheet. | 8 |
| 2 | Click the **Mode** list, then **Max intensity (MIP)**. | Set Mode to Max intensity. The particles are white. | White spots on the sheet. | 7 |
| 3 | Set **Mode** to **Isosurface**. Set the lower **Window** value to `0.8`. | Set Mode to Isosurface, and the lower Window value to 0.8. Now only the brightest objects stay. | Small grey objects on black. The sheet is gone. | 10 |
| 4 | No action. | Here the particles are brighter than all else. So you do not need a classifier. | No change. | 8 |
| 5 | Close **Render**. Click **Wand** in the section **Pick**. | In the Pick section, click Wand. | The hint at the top: click one object to pick it. | 5 |
| 6 | Click 3 particles of middle size. | Click three particles of a usual size. Each one turns amber. | **3 particles**. | 9 |
| 7 | Click **Find all like these**. Wait about 3 s. | Click Find all like these. The program looks for objects with a similar size and grey value. | **97 particles**. Found objects are pale blue, clumps are violet. | 10 |
| 8 | Highlight **Found by the program**. | It found 110 more objects. Many are very small: tiny hairs, or noise. At this voxel size nobody can tell. | 110. | 10 |
| 9 | Close **Pick**. Set the limits to `28` and `90`. | Use the same limits as in Tutorial 9: 28 and 90 µm. | **51 particles**, **In 10 clumps**: 29. | 10 |
| 10 | Close **Count**. Click the row **#30 clump ×2**. | The violet objects are large single particles. The program calls them clumps, because of their volume. | #30 is selected. | 9 |
| 11 | Click **It is one** 10 times, with 1 s between. | Look at each one and click It is one. | No clump is left in the queue. | 14 |
| 12 | Open **Count**. Highlight the number. | 32 particles. A count by eye gave 36 clear ones on this sheet, and 30 of them are in the 32. | **32 particles**. | 10 |
| 13 | No action. | Of the six missing ones, five are a little below 28 µm and one is too long. The limits decide. | No change. | 9 |
| 14 | No action. | Picking is fast for one scan. For many scans, a classifier does the same work each time. | No change. | 8 |
| 15 | Highlight **Export table...** and the grey button **Save result**. | Without a project you can export the table. To save the count, open a scan of a project. | **Save result** is grey, with a reason below it. | 9 |

## Closing card

7 seconds. Title: "You can count bright objects in one scan without training." Second line: "Next: Tutorial 12, Compare groups"

## Numbers and settings

| What | Value |
|---|---|
| View | `camera front`, `zoom 2.1` |
| Mode and window | **Isosurface**, 0.8 to 1 |
| Picks, window points | (768, 481); (504, 659); (404, 655) |
| Limits | 28 and 90 µm |
| Results that must show | 3; 97 (110 found); 51; 32 |
| Count by eye | `reference/specimen_05.csv`: 36 clear |

## Notes for the recorder

- The points are for a window of 1600 x 900 with the side panel at its start width.
- Pick particles of middle size. A large one becomes a clump itself, and it is then not in the queue (FINDINGS.md, G2).
- The review moves the camera.
- **tolerance** stays at 40.
