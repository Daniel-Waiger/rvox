# Tutorial 6: Light in the 3D view

Length: 2:26. Data: `specimen_02`. Tour: `../06-light.tour`.

## What this tutorial is going to discuss

Light shades the surfaces in the 3D view, so that you see their shape. It changes the picture only.

Opening card, 15.5 seconds. The title is the name of the tutorial. The lines are:

- See what light does to a surface
- Set the direction with one click or with a ball
- Move the light in the picture with the L key
- Fix the light to the specimen

## Before you start

State at the start: the second specimen open on the **3D view** tab. Watch tutorial 1 first.

## Scenes

Points such as (0.36, 0.32) are fractions of the slice image, or of the 3D view.

| No. | Action | Caption on the screen | The viewer must see | Seconds |
|---|---|---|---|---|
| 1 | Before the recording: view set, no preset. | This is a copy of a real scan, at a quarter of its resolution. | The grey specimen. | 6 |
| 2 | Click **Light** off in **Render**. | Clear Light. Without light the surface looks flat. | A flat picture. | 7 |
| 3 | Click **Light** on. | Select it again. Light makes edges and folds visible. | Shading is back. | 6 |
| 4 | Open **Advanced** of **Render**, then **Lighting**. | Open Advanced, then Lighting, for all light controls. | The light controls and the ball. | 6 |
| 5 | Click the number of **ambient**, type 0.10, press `Enter`. | Ambient is light from all sides. Type 0.1 for darker shadows. | Darker shadows. | 7 |
| 6 | Click **Side**. | Click Side. Low light shows small steps on the surface. | Strong shadows on one side. | 7 |
| 7 | Click **Top left**. | Click Top left, a usual light for pictures of surfaces. | Light from the top left. | 7 |
| 8 | Drag on the ball. | Drag on the ball. The bright spot is the light. | The spot and the picture change. | 9 |
| 9 | `L` + drag in the view. | Or hold L and drag in the picture itself. | A sun marker. | 10 |
| 10 | Highlight **Camera** in **Light moves with**, turn the view. | At the start, the light moves with the camera. | The bright side stays where it is in the picture. | 7 |
| 11 | Click **Specimen**, turn the view. | Click Specimen. The light stays on the specimen as you turn. | The lit side turns away. | 11 |
| 12 | Turn back, **Camera** again, **Top left**, **Point light**, drag **distance** down. | Turn back. Click Camera, and Top left. (then) Click Point light and make the distance small. (then) The light is now near. Only parts that face it are bright. | Only the upper left part stays bright. | 24 |
| 13 | Click **Reset**. | Reset sets all light values back. | The start light. | 4 |
| 14 | No action. | Light changes the picture only, never measurements or counts. | No change. | 6 |
| 15 | No action. | Light works in Composite and Isosurface, not in Max intensity. | No change. | 6 |

## Closing card

8 seconds. Title: "You can use light to show the shape of a surface." Second line: "Next: Tutorial 7, Make an analysis project"

## Numbers

The numbers were read in the recording with 0.4.0. Read each one again in a new take.

| What | Value | Mark |
|---|---|---|
| Window | 0.12 to 0.90 | read in the take |
| Ambient | 0.35 at the start, then 0.10 | read in the take |
| Point light | distance 0.600, light from the top left | read in the take |
| View | `camera bottom`, `orbit 30 -30`, `zoom 1.3` | read in the take |

## Notes for the recorder

- With **ambient** at 0.35 a point light can hardly be seen. That is why the tutorial sets 0.10.
- With the preset **Hot metal** the light is hard to see. Use the grey start colours.
- The check box is now **Light** and is a main control of **Render**. The other light controls are under **Advanced** > **Lighting**.
