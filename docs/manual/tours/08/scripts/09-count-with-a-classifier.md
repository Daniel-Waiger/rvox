# Tutorial 9: Count with a classifier

Length: 3:19 minutes. Data: project `sphere_study` with `specimen_01_spheres` (24 spheres) and `specimen_02_spheres` (15 spheres). Trial tour: `trial/09.tour`.

## What this tutorial shows

Opening card, 8 seconds. The title is the name of the tutorial. The lines are:

- Train a classifier on particles
- Count the particles of the whole scan
- Find out why the first count is wrong
- Correct the classifier and count again

## Before you start

Do Tutorial 6 first. The project sphere_study is made as in Tutorial 5, for objects of 200 µm.

## Scenes

Points such as (0.36, 0.32) are fractions of the slice image, or of the 3D view. The captions are final.

| No. | Action | Caption on the screen | Wait until you see | Seconds |
|---|---|---|---|---|
| 1 | Before the recording: specimen_01_spheres, tab **3D view**, view and window as in Tutorial 8. | The scan is real. The 24 bright spheres are not: a computer added them, so that the right count is known. | The grey specimen with small white spheres. | 9 |
| 2 | Highlight two spheres. | Each sphere is 200 µm wide: 14 voxels. Some touch each other. Now count them as if you did not know. | The spheres. | 10 |
| 3 | Click the tab **Slice view**. Slice 215. | The class Particle is what the program counts. Specimen and Background are all other voxels. | The three start classes. | 9 |
| 4 | Turn on **Paint**, radius 3.0. Paint 2 short strokes of Particle in the two spheres of this slice. | Paint Particle in the two bright spheres, with a small brush. | 124 voxels. | 9 |
| 5 | Press `2`. Paint 5 strokes: 2 in the bright structure, 2 in the grey material, 1 along the border. | Paint Specimen: the bright part, the grey part, and the border. | The strokes. | 12 |
| 6 | Press `3`. Paint 3 strokes of Background. Click **Live update**. | Paint Background. Click Live update. | The two spheres are yellow. Some small pieces of the specimen have a yellow edge. | 10 |
| 7 | Close **Classifier**. Click **Save as v1**. Click the tab **3D view**. | Save the classifier. Open the 3D view. | Version 1 is saved. | 7 |
| 8 | Click **Count from the classifier result**. Wait about 6 s. | Click Count from the classifier result. First each voxel gets a class, then the voxels become objects. | **23 particles**. | 11 |
| 9 | Highlight the large number. | 23. The right number is 24. One sphere is missing. | 23. | 6 |
| 10 | Highlight **Found by the program** and **Rejected**. | The program found 3358 objects and rejected 3339 of them. So many wrong objects are a warning. | 3 358 and 3 339. | 10 |
| 11 | Highlight the histogram and the two limits. | An object counts when its diameter is between 140 and 250 µm. The limits come from the 200 µm of the project. | The amber bars between the white lines. | 11 |
| 12 | Click **Save result**. Go to the tab **Slice view**, slice 256. Zoom in at (0.44, 0.56). | Look at the missing sphere. The edge of a small piece next to it is yellow too, so the two are one object. | A yellow sphere and yellow edges near it. | 11 |
| 13 | No action. | A sphere and an edge together are long and thin. The program rejects such an object. | No change. | 8 |
| 14 | Radius 2.0. Paint 1 stroke of Particle in this sphere. Press `2`. Paint 6 short strokes on the edges. | Teach the borders: paint Particle in this sphere, and Specimen on the edges of the small pieces. | The yellow edges go away. The sphere stays yellow. | 14 |
| 15 | Close **Classifier**. Click **Save as v2**. | Save version 2. Version 1 stays in the project. | Version 2 is saved. | 6 |
| 16 | Tab **3D view**. Click **Count from the classifier result**. Wait about 5 s. | Count again. | **24 particles**. | 9 |
| 17 | Highlight the number, then **Found by the program**. | 24, and only 427 objects in place of 3358. The few strokes at the borders made the difference. | 24 and 427. | 10 |
| 18 | No action. | In your own data you do not know the right number. Count a small part by hand and compare. | No change. | 9 |
| 19 | Highlight the amber line **Draft, not saved**. | A count is a draft until you save it. Compare uses only saved results. | The amber line. | 8 |
| 20 | Click **Save result**. | Click Save result. | The mark **S** of the scan is green. | 5 |

## Closing card

7 seconds. Title: "Many rejected objects show that the classifier needs more strokes at the borders." Second line: "Next: Tutorial 10, Count all scans and review"

## Numbers and settings

| What | Value |
|---|---|
| Smallest object of the project | 200 µm (limits 140 and 250 µm) |
| Slice 215, radius 3.0 | Particle (0.206, 0.482) to (0.214, 0.482); (0.542, 0.742) to (0.550, 0.742). Specimen and Background as in `trial/09.tour` |
| Slice 256, radius 2.0, zoom 6 notches | Particle (0.438, 0.567) to (0.446, 0.567). Specimen: 6 strokes as in `trial/09.tour` |
| Results that must show | version 1: 23 (3 358 found, 3 339 rejected); version 2: 24 (427 found) |

## Notes for the recorder

- **Live update** must be on when you paint on slice 256. When it is off, **Save as v2** stores the classifier without the new strokes, and the count stays 23 (this happened in a trial, FINDINGS.md, F3).
- Do not type a number into the second limit field (FINDINGS.md, F1).
- The colours of the objects show in the 3D view 1 to 2 seconds after the count.
- Say in the caption that the spheres were added. Do not leave this scene out.
