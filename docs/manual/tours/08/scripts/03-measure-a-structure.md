# Tutorial 3: Measure a structure

Length target: 2:35 (at most 5:00). The waits of the draft tour add up to about 2:29. Data: `specimen_01`. Tour: `../03-measure-a-structure.tour`.

## What this tutorial is going to discuss

Measurements are made on flat slices, on the tab **Slices**. This tutorial measures one dense structure, first as a length and then as areas on several slices.

Opening card, 8 seconds. The title is the name of the tutorial. The lines are:

- Measure a distance with a line
- Outline a structure with the magic wand
- Measure the same structure on more slices
- Read its volume and export the table

## Before you start

State at the start: the specimen open on the **Slices** tab. Watch tutorial 1 first.

## Scenes

Points such as (0.36, 0.32) are fractions of the slice image, or of the 3D view.

| No. | Action | Caption on the screen | The viewer must see | Seconds |
|---|---|---|---|---|
| 1 | `open` before the recording, tab **Slices**. | This is a real scan, loaded at a quarter of its resolution. (then) Each voxel is 14.17 µm wide, not 3.54 µm. | Slice XY 219. | 9 |
| 2 | Click the slice number, type 245, press `Enter`. | Click the slice number, type 245 and press Enter. | Slice 245 with a large bright oval. | 6 |
| 3 | Fold **Slice view**. | Fold the section that you do not need. | **Measure** is at the top. | 3 |
| 4 | `Ctrl` + wheel at the bright structure. | Hold Ctrl and turn the wheel to zoom in. | The structure fills the pane. | 6 |
| 5 | Click **Line** and drag across the structure. | Click Line. Drag across the structure. | Line 1 in the list. | 7 |
| 6 | Highlight the row. | The row gives length, mean grey value and position. | Length, mean grey value, position. | 7 |
| 7 | Click **Magic wand**. | Magic wand selects a connected area with a similar grey value. | **Tolerance** and **Smoothing** show. | 7 |
| 8 | Set **Tolerance** 18 and **Smoothing** 5. | Set Tolerance to 18 and Smoothing to 5. | The two values. | 8 |
| 9 | No action. | Tolerance: how far a grey value can differ from your click. (then) Smoothing averages the noise before the comparison. | No change. | 9 |
| 10 | Click inside the structure. | Click inside the structure. | An outline around the bright oval. | 7 |
| 11 | Point along the outline. | Check the outline. If it spills out, lower the Tolerance. | The outline follows the edge. | 7 |
| 12 | Type **Dense** in **Label new measurements as**. | Type a label. New measurements get this name. | The label field. | 7 |
| 13 | Two slices further, click. Four times (247, 249, 251, 253). | Go two slices further and click again. Repeat four times. | Four new rows. | 22 |
| 14 | Click **By label**. | Click By label. The program adds the areas of one label. | The group **Dense** with area and volume. | 6 |
| 15 | Highlight the volume of the group. | The volume is an estimate between the slices that you measured. | A volume in mm³. | 8 |
| 16 | No action. | It covers these slices only, not the whole structure. | No change. | 6 |
| 17 | Highlight **Export CSV...** and **Export summary CSV...**. | Export CSV saves each measurement. The summary saves label totals. | Both buttons. | 8 |

## Closing card

7 seconds. Title: "You can measure lengths, areas and a volume, and save them." Second line: "Next: Tutorial 4, Cut out a part of a scan"

## Numbers

"From the last recording" means the 0.3.0 videos. Read each number again in the new take.

| What | Value | Mark |
|---|---|---|
| Slices | 245, then 247, 249, 251, 253 | from the last recording |
| Line 1 | 2.572 mm | from the last recording |
| Wand | Tolerance 18, Smoothing 5 px | from the last recording |
| Area of the first outline | 5.546 mm² | from the last recording |
| Volume of the label Dense | 0.5072 mm³ | from the last recording |

## Notes for the recorder

- The points are fractions of the slice image, so the new panel width does not move them.
- Do not go beyond slice 254. At 257 the wand runs into the structure next to it.
- The tour has 3 UNVERIFIED comments. `../RECORDING.md` lists them.
