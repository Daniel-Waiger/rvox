# Tutorial 11: Pick and count by hand

Length: 2:19 minutes. Data: `specimen_01_spheres` (24 spheres). Trial tour: `trial/11.tour`.

## What this tutorial shows

Opening card, 8 seconds. The title is the name of the tutorial. The lines are:

- Show only the bright objects
- Pick some objects with the wand
- Let the program find the others
- Add the objects that it missed

## Before you start

Do Tutorial 1 first. You need no project and no classifier.

## Scenes

Points such as (0.36, 0.32) are fractions of the slice image, or of the 3D view. The captions are final.

| No. | Action | Caption on the screen | Wait until you see | Seconds |
|---|---|---|---|---|
| 1 | Before the recording: `open`, view and window as in Tutorial 9. | The scan is real. The 24 bright spheres are not: a computer added them, so that the right count is known. | The grey specimen with white spheres. | 9 |
| 2 | No action. | When the objects are much brighter than all else, you do not need a classifier. | No change. | 8 |
| 3 | Click the **Mode** list, then **Isosurface**. | In the Render section, set Mode to Isosurface. It draws one surface. | A rough grey surface. | 7 |
| 4 | Set the lower **Window** value to 0.72 and the upper one to 1. | Raise the lower Window value to 0.72. Now only the bright objects stay. | The spheres and some small bright pieces. | 9 |
| 5 | Close **Render**. Click **Wand** in the section **Pick**. | In the Pick section, click Wand. | The hint at the top: click one object to pick it. | 5 |
| 6 | Click 3 spheres. | Click three spheres. Each picked object turns amber. | **3 particles**. | 9 |
| 7 | Click **Find all like these**. Wait about 9 s. Cut this wait to 3 s. | Click Find all like these. The program looks for objects of the same size and grey value. | **18 particles**. Found objects are pale blue, clumps are violet. | 10 |
| 8 | Highlight a violet pair. | Violet is a clump: two spheres that touch. The program counts it as 2, from its volume. | **In 3 clumps**: 6 particles. | 9 |
| 9 | Highlight the grey spheres. | Some spheres are still grey: the program did not take them. Always look for missed objects. | 6 spheres are grey. | 9 |
| 10 | Click 5 times: four single spheres and one pair. | Click them with the wand. The pair counts as 2. | **24 particles**. | 13 |
| 11 | Scroll to **Review**. Click the last row. Press `A` three times. | Three clumps wait in the review. Each one is a pair. Press A to accept it. | **To review**: none. | 11 |
| 12 | Highlight the number. | 24: the same as the count of the classifier in Tutorial 9. | 24. | 7 |
| 13 | No action. | Picking is fast for a few bright objects. For many scans, a classifier does the same work each time. | No change. | 9 |
| 14 | Highlight **Export table...** and the grey button **Save result**. | Without a project you can export the table. To save the count, open a scan of a project. | **Save result** is grey, with a reason below it. | 9 |

## Closing card

7 seconds. Title: "You can count bright objects in one scan without training." Second line: "Next: Tutorial 12, Compare groups"

## Numbers and settings

| What | Value |
|---|---|
| Mode and window | **Isosurface**, 0.72 to 1.0 |
| First picks in the 3D view | (0.412, 0.173); (0.471, 0.205); (0.554, 0.728) |
| Later picks, window points | (610, 279); (706, 441); (516, 501); (557, 497), the pair; (594, 407) |
| Results that must show | 3; 18; 24 |

## Notes for the recorder

- The points are for the view `camera bottom`, `orbit 30 -30`, `zoom 1.2` with the side panel at its start width.
- The review moves the camera. Do all picks before it.
- **tolerance** stays at 40.
