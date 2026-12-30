# Tutorial 13: The prediction in 3D

Length: 3:34. Data: project `particle_study`, `specimen_03`. Tour: `../13-prediction-in-3d.tour`.

## What this tutorial is going to discuss

The slices show the classes one slice at a time. **Show in 3D** gives every voxel of the scan a class. In 3D you see mistakes that are hard to find slice by slice.

Opening card, 10.6 seconds. The title is the name of the tutorial. The lines are:

- Colour the whole scan by class
- Show one class only
- Work on a part of a large scan
- Export the class map and the masks

## Before you start

State at the start: a copy of the project after Tutorial 9 (not kept). Watch tutorial 9 first.

## Scenes

Points such as (0.36, 0.32) are fractions of the slice image, or of the 3D view.

| No. | Action | Caption on the screen | The viewer must see | Seconds |
|---|---|---|---|---|
| 1 | Before the recording: tab **3D view**, view set. | This is the hairy region. Particles sit on the hairs. | The grey hairs. | 6 |
| 2 | Open **Render**, **Mode** > **Max intensity (MIP)**. | Max intensity shows the brightest voxel on each line. | White spots. | 11 |
| 3 | Point at spots and at the wall. | Particles show, but they are hard to see in front of the white wall. | Spots; the white wall hides others. | 8 |
| 4 | **Composite**, tab **Analysis**, step **2 Train**, **Show in 3D**. | Go back to Composite. Then open the Analysis tab. (then) Click Show in 3D. Each voxel of the scan gets a class. | **Colours: prediction**. | 18 |
| 5 | Tick **Show only the checked classes**. | Show only the checked classes. Other voxels are left out. | Other voxels are left out. | 9 |
| 6 | Clear **Specimen**, then **Hair**. | Clear Specimen and Hair. Only Particle is left. | Only Particle is left. | 10 |
| 7 | Point at large pieces. | Most large pieces are particles. The count then checks size and shape. | No change. | 8 |
| 8 | Point at the column of small pieces. | Very small pieces in a column lie in the specimen wall. | No change. | 7 |
| 9 | No action. | 3D shows such mistakes at once. A size limit removes them. | No change. | 7 |
| 10 | Tick both classes. Tab **3D view**, **Clipping**, Z from 0.3 to 0.6. | Show all classes again. Then clip the volume on 3D view. (then) The colours are cut away together with the data. (then) The cut shows another mistake: a thin layer in the hollow is called Hair. (then) We count only Particle, so it does not change our count. | A slab. | 32 |
| 11 | Back to **Analysis**, click **Make the prediction again**. | Only inside the clip box: the program works on this part. (then) Use this to test quickly on a very large scan. | **Only the box ...**. | 15 |
| 12 | **Reset box** on **3D view**, make the prediction again. | Reset the box and predict the whole scan again. | No line about the box. | 16 |
| 13 | Click **Export prediction...**. | Click Export prediction. | The window. | 7 |
| 14 | Highlight **Class map**. | Class map: one volume with the class number of each voxel. | The check box. | 7 |
| 15 | Highlight **Masks**. | Masks: one volume per class, 255 inside and 0 outside. | The check box. | 7 |
| 16 | Highlight **Format** and the size. | TIFF opens in most programs. NRRD keeps the voxel size. | **TIFF slices**, **NRRD files**. | 7 |
| 17 | Click **Choose folder and export...**. | Choose a folder. An info file records how it was made. | The status bar. | 11 |
| 18 | No action. | After new training the picture is not current. Make it again. | No change. | 7 |

## Closing card

8.8 seconds. Title: "You can see one class in 3D, find mistakes, and export masks." Second line: "Next: Tutorial 14, Count with a classifier"

## Numbers

"From the last recording" means the 0.3.0 videos. Read each number again in the new take.

| What | Value | Mark |
|---|---|---|
| Time of the prediction | shown under **Current** | to measure |
| Size of the export | about 248 MB in the old recording | to measure |
| Part classified with the box | 30 % of the scan in the old recording | to measure |

## Notes for the recorder

- `RVOX_PREDICTION_EXPORT` is an empty folder that exists, in the neutral work folder. Delete its files after the take.
- The export is about 250 MB: a heavy write. Put the work folder on a disk that can take it.
