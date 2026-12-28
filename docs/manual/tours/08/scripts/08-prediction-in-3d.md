# Tutorial 8: The prediction in 3D

Length: 2:57 minutes. Data: project `my_study`, version 1 of Tutorial 6. Trial tour: `trial/08.tour`.

## What this tutorial shows

Opening card, 8 seconds. The title is the name of the tutorial. The lines are:

- Colour the whole scan by class
- Show one class only
- Work on a part of the scan
- Export the class map and the masks

## Before you start

Do Tutorial 6 first. Classifier version 1 is saved.

## Scenes

Points such as (0.36, 0.32) are fractions of the slice image, or of the 3D view. The captions are final.

| No. | Action | Caption on the screen | Wait until you see | Seconds |
|---|---|---|---|---|
| 1 | Before the recording: specimen_01, tab **3D view**, view **Bottom** turned by `orbit 30 -30`, `zoom 1.2`, all sections closed but **Prediction**. | The classifier worked on slices. Now it gives a class to each voxel of the scan. | The grey volume with haze. | 8 |
| 2 | Click **Show prediction in 3D**. | Click Show prediction in 3D. The colours fill the picture from the front. | The box at the top left counts up. It ends with **Colours: prediction** after about 1 second. | 8 |
| 3 | Point at the line below **Current**. | This scan has 223 million voxels. The time depends on your graphics card. | **made in 0.9 s on 2 graphics cards** or a similar line. | 8 |
| 4 | Highlight the legend at the top left. | Blue is Soft. Dense is inside, so you do not see it yet. | The legend with Dense and Soft. | 7 |
| 5 | Select **Show only the checked classes**. | Select Show only the checked classes. The voxels of all other classes are left out. | The haze is gone. The blue specimen stands free. | 9 |
| 6 | Clear the check box **Soft**. | Clear Soft. Only Dense is left. | One large yellow structure and many small yellow pieces. | 7 |
| 7 | No action. | The large piece is right. The small pieces are mistakes. In 3D you see mistakes that one slice hides. | No change. | 10 |
| 8 | No action. | To correct them, go back to the slices, paint Soft on such places, and train again. | No change. | 8 |
| 9 | Select **Soft**. Open the section **Clipping**. Set **Z (slices)** max to 0.65, then min to 0.45. | Show Soft again. Set the clipping of Z to 0.45 and 0.65 to look inside. | A thick slab. Dense is yellow inside the blue material. | 12 |
| 10 | Close **Clipping**. Highlight **Only inside the clip box**. | Only inside the clip box is selected. The next prediction works on this part only. | The check box. | 8 |
| 11 | Click **Make the prediction again**. | Click Make the prediction again. Use a small box to test a classifier on a very large scan. | The line **Only the box ... has classes (20 % of the scan)**. | 9 |
| 12 | Open **Clipping**. Click **Reset box**. Close it. Click **Make the prediction again**. | Reset the box and make the prediction of the whole scan again. | **Colours: prediction**, without the line about the box. | 9 |
| 13 | Click **Export prediction...**. | Click Export prediction. | The window **Export prediction**. | 4 |
| 14 | Highlight **Class map**. | Class map is one volume. Each voxel holds the number of its class: 1, 2 or 3. | The check box. | 9 |
| 15 | Highlight **Masks**. | Masks are one volume for each class: 255 where the class is, 0 elsewhere. | The check box. | 8 |
| 16 | Highlight **Format**. | TIFF slices open in most programs. NRRD is one file for each volume and keeps the voxel size. | Two choices, and the size: about 890 MB. | 9 |
| 17 | Click **Choose folder and export...**. Wait 3 s. | Click Choose folder and export. The program makes a folder with the files and an info file. | The status bar: **Prediction exported** (1756 files). | 9 |
| 18 | Go to the tab **Slice view**. Paint one stroke of Soft. Click **Train now**. Go back to the tab **3D view**. | When you train again, the old prediction does not change by itself. | The legend says **Not current: the classifier changed**. | 11 |
| 19 | Highlight the line. | Not current means: this picture was made with the classifier from before. Make it again. | The amber line. | 9 |

## Closing card

7 seconds. Title: "You can see a class in 3D, find mistakes there, and export masks for other programs." Second line: "Next: Tutorial 9, Count objects with a classifier"

## Numbers and settings

| What | Value |
|---|---|
| Clipping | Z max `0.65` first, then Z min `0.45` |
| Export | **Class map** and **Masks**, **TIFF slices** |
| Last stroke | Soft, slice 220, (0.70, 0.50) to (0.76, 0.50) |

## Notes for the recorder

- Recording tour: `08-prediction-in-3d.tour`. The video has 3:14 minutes.
- The run needs about 1 second. Take the start of the fill in the picture: do not speed it up.
- Type Z max first. The fields are `text[3]:"1.000"` and `text[3]:"0.000"`. Type fast: while you type, the box has no size for a moment.
- The export writes 1756 files (890 MB). `make.sh` empties the export folder before each take. Delete the files after the recording.
- After the export the status bar shows the folder. Use a neutral export folder (PLAN.md).
- After the stroke of scene 18 the warning about the latest strokes shows until **Train now** has run.
- `text:"Soft"`: the first one is in the legend while the class is checked, the second one is the check box.
