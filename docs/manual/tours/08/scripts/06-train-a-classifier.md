# Tutorial 6: Train a classifier

Length: 3:04 minutes. Data: project `my_study` with `specimen_01`, `specimen_02`. Trial tour: `trial/06.tour`.

## What this tutorial shows

Opening card, 8 seconds. The title is the name of the tutorial. The lines are:

- What a class and a classifier are
- Paint a few strokes of each class
- Let the program learn while you paint
- Correct mistakes at the borders
- Save the classifier

## Before you start

Do Tutorial 5 first. The project my_study is open.

## Scenes

Points such as (0.36, 0.32) are fractions of the slice image, or of the 3D view. The captions are final.

| No. | Action | Caption on the screen | Wait until you see | Seconds |
|---|---|---|---|---|
| 1 | Before the recording: open specimen_01 from the tree, tab **Slice view**, slice 220, sections **Slice view** and **Measure** closed. | You want to know which voxels are dense, which are soft, and which are background. | Slice 220 of specimen_01. | 7 |
| 2 | No action. | A class is one kind of material. You paint examples. The classifier learns to tell them apart. | No change. | 8 |
| 3 | Click **Particle**, then **Rename**. Type `Dense`. Press `Enter`. Click **Specimen**, then **Rename**. Type `Soft`. Press `Enter`. | Click a class and Rename. Here the classes are Dense, Soft and Background. | The three names. | 11 |
| 4 | Click **Paint**. Click **Dense**. Drag 2 strokes in the bright structure. | Turn on Paint. Paint two strokes of Dense in the bright structure. | Two yellow strokes, 2 082 voxels. | 9 |
| 5 | Press `2`. Drag 2 strokes in the grey material. | Press 2 with the pointer on the slice. Paint two strokes of Soft. | Two blue strokes. | 7 |
| 6 | Press `3`. Drag 1 stroke in the air and 1 outside the container. | Press 3. Paint Background: in the air, and outside the container too. | Two purple strokes. | 8 |
| 7 | No action. | A few strokes at different places teach more than one large area. Similar voxels add nothing new. | 6 strokes. | 8 |
| 8 | Click **Live update**. | Click Live update. The program learns from the strokes and colours each voxel of the slice. | The button is green: **Live update: on**. The slice has three colours after about 1 second. | 9 |
| 9 | Highlight **Out-of-bag check**. | This line says 100 % right. Do not trust it yet. Look at the border of the specimen. | **100 % right**. | 8 |
| 10 | Hold `Ctrl`. Turn the wheel 6 notches at (0.60, 0.14). | Zoom in. The border has a thin yellow line. The program calls it Dense, and that is wrong. | A thin broken yellow line on the outer edge and around the holes. | 9 |
| 11 | No action. | Why? The edge is a little brighter than the inside, and you painted no edge. | No change. | 7 |
| 12 | `Shift` + wheel until the brush radius is 2.0. Press `2`. Drag along the inner side of the border. | Make the brush small. Paint Soft along the border. | The yellow line is gone, also in the places that you did not paint. | 10 |
| 13 | Press `3`. Drag along the outer side of the border. | Paint Background right next to it. The two strokes show the program where the edge is. | A purple line outside the edge. | 8 |
| 14 | Open **Slice view**. Click **Fit image to view**. Close the section. | Fit the image again. Now see what one wrong stroke does. | The whole slice. | 6 |
| 15 | Press `2`. Drag one stroke into the air, from (0.45, 0.60) to (0.30, 0.65). | This stroke of Soft goes into the air. Blue spreads to other places that are not soft. | Blue around the specimen and on the container. | 9 |
| 16 | Click **Undo**. | Click Undo. The wrong stroke is gone, and the picture is right again. | The picture from before. | 6 |
| 17 | Set the radius to 5.0. Press `2`. Paint 3 short strokes on yellow spots in the soft material. | Paint Soft on the yellow spots that are not dense. | Most yellow spots are gone. | 9 |
| 18 | Press `3`. Paint 2 strokes: outside the container and in the narrow gap. | Paint Background in the narrow gap too. | The gap is purple. | 7 |
| 19 | Click **Paint** to turn it off. Set slice 300. | Go to a slice without strokes. This is where you see if the classifier is good. | The colours fit, with a few yellow spots. | 9 |
| 20 | Click **Live update** to stop it. | Click Live update again to stop. While it is off, the program only stores your strokes. | The button is grey. | 7 |
| 21 | Click **Save as v1**. | Click Save. The classifier is now version 1 of this project. | The status bar says that version 1 is saved. The button says **Save as v2**. | 7 |

## Closing card

7 seconds. Title: "A classifier needs few strokes, at different places, and at the borders." Second line: "Next: Tutorial 7, Check a classifier"

## Numbers and settings

| What | Value |
|---|---|
| Slice | 220, then 300 |
| Classes | 1 Dense, 2 Soft, 3 Background |
| Brush | radius 5.0; 2.0 at the border |
| Dense strokes | (0.27, 0.24) to (0.33, 0.38); (0.36, 0.50) to (0.42, 0.40) |
| Soft strokes | (0.50, 0.20) to (0.66, 0.24); (0.68, 0.68) to (0.84, 0.60) |
| Background strokes | (0.10, 0.75) to (0.38, 0.85); (0.03, 0.04) to (0.12, 0.05) |
| Border | Soft (0.55, 0.112) to (0.67, 0.197) via (0.595, 0.136) and (0.638, 0.171); Background (0.565, 0.102) to (0.685, 0.183) via (0.604, 0.118) and (0.645, 0.150) |
| Corrections | Soft (0.49, 0.50) to (0.52, 0.55); (0.60, 0.67) to (0.60, 0.71); (0.72, 0.585) to (0.76, 0.57). Background (0.10, 0.17) to (0.17, 0.10); (0.56, 0.605) to (0.64, 0.585) |

## Notes for the recorder

- Recording tour: `06-train-a-classifier.tour`. The video has 3:43 minutes.
- Numbers of the take: 2 082 voxels after the two Dense strokes; out-of-bag 100 % before the corrections and 98 % after them.
- `make.sh` puts the project of Tutorial 5 back before each take: the strokes are saved at once.
- The names and colours of the classes are kept with the project.
- Rest the pointer on an empty part of the window. On a control it opens the help text of the control.
- While **Paint** is on, a double-click paints. It does not fit the image. Use **Fit image to view**.
- The colours need 1 to 2 seconds after each stroke. Wait 3 seconds.
- Stay on the inner side with the border stroke. A stroke that touches the air spoils the lesson.
