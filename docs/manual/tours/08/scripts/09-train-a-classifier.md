# Tutorial 6: Train a classifier

Length: 3:12 minutes by the scenes, 4:05 minutes as recorded. Data: project `particle_study`, scan `specimen_03`. Trial tour: `trial/06.tour`.

## What this tutorial shows

Opening card, 8 seconds. The title is the name of the tutorial. The lines are:

- What a class and a classifier are
- Paint a few strokes of each class
- Teach the difference between a particle and a hair
- Correct mistakes and save the classifier

## Before you start

Do Tutorial 5 first. The project particle_study is open.

## Scenes

Points such as (0.36, 0.32) are fractions of the slice image, or of the 3D view. The captions are final.

| No. | Action | Caption on the screen | Wait until you see | Seconds |
|---|---|---|---|---|
| 1 | Before the recording: open specimen_03 from the tree, tab **Slice view**, slice 90, zoom 5 notches at (0.50, 0.42), sections **Slice view** and **Measure** closed. | This is one slice of a hairy specimen. The two white spots are particles that sit on the hairs. | The specimen wall, many thin hairs and two white spots. | 8 |
| 2 | Point at a spot, then at a hair, then at the wall. | The particles, the hairs and the specimen are all bright. Brightness alone does not tell them apart. | No change. | 9 |
| 3 | No action. | So you train a classifier. A class is one kind of thing. You paint examples, and the program learns. | No change. | 8 |
| 4 | Click **Add class...**. Click **Class 4**, then **Rename**. Type `Hair`. Press `Enter`. | Three classes are there: Particle, Specimen, Background. Add a class and call it Hair. | Four classes. Hair is number 4. | 10 |
| 5 | Click **Paint**. Set the radius to 2.0. Click **Particle**. Paint 1 short stroke in each white spot. | Turn on Paint. Make the brush small. Paint Particle in the two white spots. | Two yellow marks, 63 voxels. | 9 |
| 6 | Press `2`. Paint 2 strokes on the wall. | Press 2 with the pointer on the slice. Paint Specimen on the wall. | Two blue strokes. | 7 |
| 7 | Press `3`. Paint 1 stroke in the air and 1 in the hollow. | Press 3. Paint Background: in the air, and in the hollow part. | Two purple strokes. | 7 |
| 8 | Set the radius to 1.0. Press `4`. Paint 2 long hairs. | Press 4. Paint Hair along two long hairs. | Two green strokes. | 9 |
| 9 | No action. | A few strokes at different places teach more than one large area. Similar voxels add nothing new. | 8 strokes. | 8 |
| 10 | Click **Live update**. | Click Live update. The program learns, and gives a class to each voxel of the slice. | The button is green: **Live update: on**. The slice has four colours after about 1 second. | 8 |
| 11 | Set slice 60. Zoom in 3 notches at (0.60, 0.17). | Go to another slice. Here you look along the hairs, so each hair is a small bright spot. | Many green spots. Some have a yellow core. | 9 |
| 12 | Highlight the spots below the wall. | Look at the yellow cores. The program calls the middle of these hairs Particle. That is wrong. | Yellow cores in about ten hairs. | 9 |
| 13 | No action. | Why? In one slice, a hair that is cut across looks like a small particle. The slices above and below show the difference. | No change. | 10 |
| 14 | Press `4`. Zoom out again. Paint Hair on some of these spots with short strokes. | Paint Hair on some of these spots. The program also looks at the voxels above and below. | The yellow cores are gone, also in spots that you did not paint. The large particle stays yellow. | 13 |
| 15 | Set slice 90. Press `2`. Paint 2 strokes on the bright wall at the right. Press `4`. Paint short hairs. | Go back. The bright wall at the right was yellow too. Paint Specimen there, and Hair on some short hairs. | The wall is blue. | 13 |
| 16 | Press `1`. Drag one stroke along a hair, from (0.46, 0.440) to (0.485, 0.462). | See what one wrong stroke does. This one says that a hair is a particle. | Yellow edges on almost all hairs and on the wall. | 9 |
| 17 | Click **Undo**. | Click Undo. One wrong stroke can spoil the result, so look at the picture after each stroke. | The picture from before. | 9 |
| 18 | Click **Paint** to turn it off. Set slice 160. | Go to a slice without strokes. The hairs are green, the wall is blue, and one particle is yellow. | The colours fit. | 9 |
| 19 | Click **Live update** to stop it. | Click Live update to stop. While it is off, the program only stores your strokes. | The button is grey. | 7 |
| 20 | Click **Save as v1**. | Click Save as v1. The classifier is now version 1 of this project. | The status bar says that version 1 is saved. The button says **Save as v2**. | 6 |

## Closing card

7 seconds. Title: "Show the program what a particle is, and also what only looks like one." Second line: "Next: Tutorial 7, Check a classifier"

## Numbers and settings

| What | Value |
|---|---|
| Slices | 90, 60, 90, then 160 |
| Classes | 1 Particle, 2 Specimen, 3 Background, 4 Hair |
| Brush | radius 2.0; from the first Hair stroke on 1.0 |
| First strokes, slice 90 | Particle (0.441, 0.304) to (0.447, 0.318); (0.480, 0.560) to (0.480, 0.572). Specimen (0.525, 0.18) to (0.565, 0.36); (0.62, 0.55) to (0.65, 0.62). Background (0.35, 0.35) to (0.37, 0.65); (0.595, 0.15) to (0.61, 0.28). Hair (0.43, 0.148) to (0.50, 0.207); (0.43, 0.200) to (0.50, 0.272) |
| Corrections | All strokes are in `trial/06.tour`: Hair on slice 60; 2 of Specimen and Hair on slice 90 |
| Voxels that must show | 1 179 after the first strokes, 1 479 at the end |

## Notes for the recorder

- The recording tour is `../06-train-a-classifier.tour`. It gives the same labels as the trial tour,
  byte for byte.
- Some strokes of the trial lie at the right edge of the slice pane or outside it. One Hair stroke of
  slice 90 is outside the pane and paints nothing: the recording does not have it, and the captions do
  not name it. The strokes at the edge paint only in part. Keep them.
- Paint at the zoom of the start (5 notches). Another zoom moves a stroke by a voxel, and the numbers
  of Tutorials 7 to 10 change. The zoom on slice 60 is only for the eye: zoom out before you paint.
- The caption of scene 20 is at the top, because the button **Save** is low in the window.
- Start each take from the project of Tutorial 5: the strokes are saved at once.
- The colours need about half a second after a stroke. Wait 3 seconds.
- Rest the pointer on an empty part of the window. On a control it opens the help text.
- The strokes on the spots of slice 60 are 5 voxels long. Use the values of the trial tour.
- Tutorials 7 to 10 use the numbers that follow from these strokes. Do not change a stroke.
