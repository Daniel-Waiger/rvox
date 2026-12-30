# Tutorial 8: The prediction in 3D

Length: 2:48 minutes by the scenes, 3:23 minutes as recorded. Data: project `particle_study`, version 1 of Tutorial 6. Trial tour: `trial/08.tour`.

## What this tutorial shows

Opening card, 8 seconds. The title is the name of the tutorial. The lines are:

- See the particles before the training
- Colour the whole scan by class
- Show one class only
- Export the class map and the masks

## Before you start

Do Tutorial 6 first. Classifier version 1 is saved.

## Scenes

Points such as (0.36, 0.32) are fractions of the slice image, or of the 3D view. The captions are final.

| No. | Action | Caption on the screen | Wait until you see | Seconds |
|---|---|---|---|---|
| 1 | Before the recording: specimen_03, tab **3D view**, `camera bottom`, `orbit 20 -20`, `zoom 1.7`, window 0.25 to 1, all sections closed but **Prediction**. | This is the hairy region in 3D. Particles sit between the hairs, but most of them are hard to see. | The grey hairs. | 8 |
| 2 | Open **Render**. Set **Mode** to **Max intensity (MIP)**. | Set the mode to Max intensity. It shows the brightest voxel on each line of sight. | White spots on grey hairs, and the white wall. | 8 |
| 3 | Point at some white spots. | Now you see the particles as white spots. In front of the white wall you cannot see them. | No change. | 9 |
| 4 | Set **Mode** to **Composite**. Close **Render**. Click **Show prediction in 3D**. | Go back to Composite. Click Show prediction in 3D. Each voxel of the scan gets a class. | The box at the top left ends with **Colours: prediction** after less than 1 second. The hairs are green. | 10 |
| 5 | Select **Show only the checked classes**. | Select Show only the checked classes. All other voxels are left out. | The legend says **Other voxels are left out**. | 8 |
| 6 | Clear the check box **Specimen**, then the check box **Hair**. | Clear Specimen, then Hair. Only the class Particle is left. | Yellow pieces on black. | 9 |
| 7 | Point at the large pieces. | The large pieces are particles. This is what the program will count. | No change. | 7 |
| 8 | Point at the column of small pieces. | The column of very small pieces is not. These are bright places in the specimen wall. | No change. | 9 |
| 9 | No action. | In 3D you see such mistakes at once. In the count, a size limit takes them out. | No change. | 8 |
| 10 | Select **Specimen** and **Hair**. Open **Clipping**. Set **Z (slices)** max to 0.6, then min to 0.3. | Show all classes again. Set the clipping of Z to 0.3 and 0.6 to look inside. | A slab. The wall is blue, the hairs are green, one particle is yellow. | 12 |
| 11 | Close **Clipping**. Click **Make the prediction again**. | With Only inside the clip box, the program works on this part only. Use it to test on a very large scan. | The line **Only the box ... has classes (30 % of the scan)**. | 10 |
| 12 | Open **Clipping**. Click **Reset box**. Close it. Click **Make the prediction again**. | Reset the box and make the prediction of the whole scan again. | **Colours: prediction**, without the line about the box. | 9 |
| 13 | Click **Export prediction...**. | Click Export prediction. | The window **Export prediction**. | 4 |
| 14 | Highlight **Class map**. | Class map is one volume. Each voxel holds the number of its class, from 1 to 4. | The check box. | 8 |
| 15 | Highlight **Masks**. | Masks are one volume for each class: 255 where the class is, 0 elsewhere. | The check box. | 8 |
| 16 | Highlight **Format**. | TIFF slices open in most programs. NRRD is one file for each volume and keeps the voxel size. | Two choices, and the size: about 248 MB. | 9 |
| 17 | Click **Choose folder and export...**. Wait 2 s. | Click Choose folder and export. The program makes a folder with the files and an info file. | The status bar: **Prediction exported** (1650 files). | 9 |
| 18 | No action. | When you train again, this picture is not current. The section says so, and you make it again. | No change. | 8 |

## Closing card

7 seconds. Title: "You can see one class in 3D, find mistakes there, and export masks." Second line: "Next: Tutorial 9, Count with a classifier"

## Numbers and settings

| What | Value |
|---|---|
| View | `camera bottom`, `orbit 20 -20`, `zoom 1.7`, window 0.25 to 1 |
| Clipping | Z max `0.6` first, then Z min `0.3` |
| Export | **Class map** and **Masks**, **TIFF slices** |

## Notes for the recorder

- The recording tour is `../08-prediction-in-3d.tour`. In scenes 3, 7 and 8 the pointer goes to places in
  the 3D view that are given in window pixels. They belong to the view of scene 1.
- The prediction needs 0.2 to 0.4 seconds. The fill is hardly visible.
- Type Z max first. The fields are `text[3]:"1.000"` and `text[3]:"0.000"`.
- `text:"Hair"` and `text:"Specimen"`: the first one is in the legend while the class is checked, the second one is the check box.
- After the export the status bar shows the folder. Use a neutral export folder and delete the files after the recording.
