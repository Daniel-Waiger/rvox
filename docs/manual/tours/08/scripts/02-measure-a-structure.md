# Tutorial 2: Measure a structure

Length: 2:28 minutes. Data: `specimen_01`. Trial tour: `trial/02.tour`.

## What this tutorial shows

Opening card, 8 seconds. The title is the name of the tutorial. The lines are:

- Measure a distance with a line
- Outline a structure with the magic wand
- Measure the same structure on more slices
- Read its volume and export the table

## Before you start

Do Tutorial 1 first. The dataset is open.

## Scenes

Points such as (0.36, 0.32) are fractions of the slice image, or of the 3D view. The captions are final.

| No. | Action | Caption on the screen | Wait until you see | Seconds |
|---|---|---|---|---|
| 1 | `open` before the recording. The tab **Slice view** is open. | The example is a real scan at a quarter of its resolution: 14.17 µm for each voxel, not 3.54 µm. | Slice XY 219. | 8 |
| 2 | Click the slice number (219). Type `245`. Press `Enter`. | Click the slice number, type 245 and press Enter. | Slice 245. A large bright oval is at the left. | 6 |
| 3 | Close the sections **Slice view**, **Classifier**, **Features** and **Training**. | Close the sections that you do not need. | **Measure** is at the top. | 4 |
| 4 | Hold `Ctrl`. Turn the wheel 3 notches at (0.30, 0.34). | Hold Ctrl and turn the wheel to zoom to the bright structure. | The bright structure fills the pane. | 6 |
| 5 | Click **Line**. Drag from (0.205, 0.34) to (0.46, 0.34). | Click Line. Drag across the structure. | Line 1 is in the list: 2.572 mm. | 8 |
| 6 | Highlight the row of the list. | The list shows the length, the mean grey value, and the position in the scan. | **mean ± sd** and the xyz values are visible. | 7 |
| 7 | Click **Magic wand**. | Click Magic wand. It selects the connected area with a similar grey value. | **Tolerance** 16 and **Smoothing** 0 px show. | 7 |
| 8 | Click the **Tolerance** value. Type `18`. Press `Enter`. Click the **Smoothing** value. Type `5`. Press `Enter`. | Set Tolerance to 18 and Smoothing to 5. | **Tolerance** 18, **Smoothing** 5 px. | 8 |
| 9 | No action. | Tolerance is how far a grey value can differ. Smoothing averages the noise before the comparison. | No change. | 8 |
| 10 | Click at (0.36, 0.32). | Click inside the structure. | An outline goes around the bright oval. Area 5.546 mm². | 7 |
| 11 | Point along the outline. | Compare the outline with the picture. When it runs into the next structure, use a lower Tolerance. | The outline follows the edge. | 8 |
| 12 | Click the field **Label new measurements as**. Type `Dense`. Press `Enter`. | Type a label. New measurements get this name. | The field shows Dense. | 7 |
| 13 | Turn the wheel 2 notches towards you. Click at (0.36, 0.32). Do this four times (slices 247, 249, 251, 253). | Go 2 slices further and click again. Do this on four slices. | Four new rows with the label Dense. | 18 |
| 14 | Click **By label**. | Click By label. The program adds the areas of one label. | The group Dense: 4 measurements, the area and the volume. | 7 |
| 15 | Highlight the volume of the group. | The volume is an estimate: it fills the space between the slices that you measured. | **volume** in mm³. | 8 |
| 16 | No action. | It covers only these slices, not the whole structure. Tutorial 6 shows a way for the whole scan. | No change. | 8 |
| 17 | Highlight **Export CSV...**, then **Export summary CSV...**. | Export CSV saves each measurement. Export summary CSV saves the totals of each label. | Both buttons are visible. | 8 |

## Closing card

7 seconds. Title: "You can measure lengths, areas and a volume, and save them." Second line: "Next: Tutorial 3, Make a movie"

## Numbers and settings

| What | Value |
|---|---|
| Slices | 245 (unlabelled), then 247, 249, 251, 253 |
| Zoom | `Ctrl` + 3 notches at (0.30, 0.34) |
| Wand | **Tolerance** 18, **Smoothing** 5 px, click at (0.36, 0.32) |
| Label | Dense |

## Notes for the recorder

- `slice.index` is the slider. Click the number (`text:"219"`), or the click moves the slider.
- Do not go beyond slice 254. At 257 the wand runs into the structure next to it (seen in the trial).
- A tolerance of 22 also runs out, on slice 235.
