# Tutorial 4: Light in the 3D view

Length: 1:55 minutes. Data: `specimen_02`. Trial tour: `trial/04.tour`.

## What this tutorial shows

Opening card, 8 seconds. The title is the name of the tutorial. The lines are:

- See what light does to a surface
- Set the direction with one click or with a ball
- Move the light in the picture with the L key
- Fix the light to the specimen

## Before you start

Do Tutorial 1 first. A dataset is open.

## Scenes

Points such as (0.36, 0.32) are fractions of the slice image, or of the 3D view. The captions are final.

| No. | Action | Caption on the screen | Wait until you see | Seconds |
|---|---|---|---|---|
| 1 | Before the recording: `open`, window 0.12 to 0.90, `camera bottom`, `orbit 30 -30`, `zoom 1.3`, sections closed but **Render**. No preset: grey shows the light best. | The example is a real scan at a quarter of its resolution: 14.17 µm for each voxel, not 3.54 µm. | The grey specimen in 3D. | 8 |
| 2 | Click **Lighting** in the section **Render**. | In the Render section, click Lighting. | The light controls and a light ball. | 5 |
| 3 | Clear **Enabled**. | Clear Enabled. Without light the surface looks flat. | The picture has less depth. The sliders are grey. | 7 |
| 4 | Select **Enabled**. | Select it again. Light makes edges and folds visible. | The shading is back. | 6 |
| 5 | Click **Side**. | Click Side. Light from the side shows small steps on the surface. | Strong shadows on one side. | 7 |
| 6 | Click **Top left**. | Click Top left. This is the usual light for pictures of surfaces. | The light comes from the top left. | 7 |
| 7 | Drag on the light ball from the middle to (0.15, 0.6). | Drag on the ball to choose any direction. The bright spot is the light. | The spot and the picture change together. | 8 |
| 8 | Hold `L`. Left drag from (0.4, 0.5) to (0.62, 0.3) in the 3D view. Release. | Or hold L and drag in the picture. The sun shows where the light comes from. | A sun on a line, and the word **Light** at the top. | 9 |
| 9 | Highlight the row **Light moves with**. | At the start the light moves with the camera: it comes from the same side of the screen. | **Camera** is selected. | 8 |
| 10 | Click **Specimen**. Left drag from (0.4, 0.5) to (0.62, 0.5). | Click Specimen. Now the light stays on the specimen while you turn the view. | The lit side turns away. | 9 |
| 11 | Click **Camera**. Select **Point light**. | Point light puts the light near the volume. Near parts get other light than far parts. | **distance** can be changed. | 8 |
| 12 | Click **Reset**. | Reset sets all light values back. | The start light. | 4 |
| 13 | No action. | The light changes only the picture. Measurements and counts do not use it. | No change. | 7 |
| 14 | No action. | Light works in Composite and Isosurface. It has no effect in Max intensity. | No change. | 7 |

## Closing card

7 seconds. Title: "You can use light to show the shape of a surface." Second line: "Next: Tutorial 5, Make an analysis project"

## Numbers and settings

| What | Value |
|---|---|
| Window | 0.12 to 0.90 |
| Camera | `camera bottom`, `orbit 30 -30`, `zoom 1.3` |
| Light | **Side**, **Top left**, ball at (0.15, 0.6), `L` drag to (0.62, 0.3) |

## Notes for the recorder

- With **Hot metal** the light is hard to see. Use the grey start colours.
- `text:"Specimen"` is one time on the screen here: no project is open.
