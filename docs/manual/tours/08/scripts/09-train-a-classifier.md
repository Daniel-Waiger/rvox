# Tutorial 9: Train a classifier

Length: 4:02. Data: project `particle_study`, `specimen_03`. Tour: `../09-train-a-classifier.tour`.

## What this tutorial is going to discuss

Grey value alone does not tell a particle from a hair: both are bright. A classifier can. A **class** is one kind of thing. You paint a few examples of each class, and the program learns what they look like.

Opening card, 13.5 seconds. The title is the name of the tutorial. The lines are:

- What a class and a classifier are
- Paint a few strokes of each class
- Teach the difference between a particle and a hair
- Correct mistakes and save the classifier

## Before you start

State at the start: the project after Tutorial 7. Watch tutorial 7 first.

## Scenes

Points such as (0.36, 0.32) are fractions of the slice image, or of the 3D view.

| No. | Action | Caption on the screen | The viewer must see | Seconds |
|---|---|---|---|---|
| 1 | Before the recording: `specimen_03`, slice 90. | Two white spots here are particles that sit on hairs. | The wall, thin hairs, two white spots. | 8 |
| 2 | Point at a spot, a hair, the wall. | Particles, hairs and specimen are all bright. (then) So brightness alone cannot tell them apart. | No change. | 10 |
| 3 | No action. | A class is one kind of thing. You paint examples. (then) The program learns the look of each class from them. | No change. | 11 |
| 4 | **Add class...**, rename class 4 to `Hair`. | There are three classes. Add a fourth and call it Hair. | Four classes. | 10 |
| 5 | **Paint** on, small brush, one stroke in each white spot. | Turn on Paint, make the brush small, paint Particle. | Two marks. | 14 |
| 6 | Press `2`, paint two strokes on the wall. | Press 2 over the slice. Paint Specimen on the wall. | Two strokes of Specimen. | 9 |
| 7 | Press `3`, paint the air and the hollow part. | Press 3. Paint Background in the air and the hollow. | Two strokes of Background. | 9 |
| 8 | Brush smaller, zoom in, press `4`, paint two long hairs, zoom out. | Press 4. Zoom in and paint Hair along two long hairs. | Two strokes of Hair, each on a hair. | 13 |
| 9 | No action. | A few strokes in different places teach the most. | Eight strokes. | 4 |
| 10 | Click **Live update**. | Click Live update. Every voxel of the slice gets a class. | **Live update: on**; four colours. | 10 |
| 11 | Slice 60, zoom in. | On another slice, each hair is a small bright spot. | Green spots, some with a yellow core. | 10 |
| 12 | Point at yellow cores. | The large spot is a particle. The small hair centres are not. | Yellow cores in about ten hairs. | 10 |
| 13 | No action. | A hair cut across looks like a small particle. (then) The slices above and below show the difference. | No change. | 12 |
| 14 | Zoom out, press `4`, paint Hair on some spots. | Paint Hair on some spots. The program looks above and below. | The yellow cores are gone. | 21 |
| 15 | Slice 90, paint Specimen on the bright wall, Hair on short hairs. | Back on slice 90, paint the bright wall as Specimen. | The wall is blue. | 20 |
| 16 | Point at the place below the wall and at a gap. | Some dark gaps between the hairs are called Hair. Wrong too. (then) Press 3. Paint Background in gaps, beside the wall, and in the air. (then) Now most gaps are Background. Paint where two classes meet. | Dark places with the colour of Hair. | 24 |
| 17 | Press `1`, one stroke along a hair. | Now one wrong stroke: a hair painted as Particle. | Yellow edges on many hairs. | 11 |
| 18 | Click **Undo**. | Click Undo. Look at the picture after each stroke. | The picture from before. | 10 |
| 19 | Slice 158, press `1`, one stroke in the bright spot. | Slice 158: this bright spot is a particle, but it is called Hair. (then) Press 1 and paint it. Particles of all sizes teach more. | The spot turns yellow. | 12 |
| 20 | **Paint** off, slice 120. | Check a slice without strokes. Do the colours fit? (then) Mostly. A few specks in the wall are called Particle. Look at more slices. | Colours fit on a slice without strokes, but for a few specks in the wall. | 13 |
| 21 | Click **Live update** to stop. | Click Live update again to stop training. | The button is off. | 8 |
| 22 | Click **Save as new version**. | Save it. The classifier becomes version 1 of the project. | The status bar says that version 1 is saved. | 10 |

## Closing card

8.5 seconds. Title: "Show the program a particle, and also what only looks like one." Second line: "Next: Tutorial 10, Start from proposed classes"

## Numbers

"From the last recording" means the 0.3.0 videos. Read each number again in the new take.

| What | Value | Mark |
|---|---|---|
| Slices | 90, 60, 90, then 160 | from the last recording |
| Classes | 1 Particle, 2 Specimen, 3 Background, 4 Hair | from the last recording |
| Painted voxels after the first strokes / at the end | 1179 / 1479 | from the last recording; the new pane can change them |
| Brush | radius 2.0, from the first Hair stroke 1.0 | from the last recording |

## Notes for the recorder

- The strokes decide the numbers of Tutorials 11 to 15 and 17. Read every number again after this take.
- Start each take from the project of Tutorial 7: the strokes are saved at once.
- One Hair stroke of the old trial lay outside the slice pane and painted nothing. It is still left out. The pane is larger now, so check that no other stroke changes what it paints.
- Keep the project after this tutorial (`after09`).
