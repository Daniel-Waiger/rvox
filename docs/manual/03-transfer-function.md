# Colours: the transfer function

This chapter explains the **Colours** section of the side panel on the **3D view** tab. The section holds the transfer function, which decides which structures you see in the 3D view and what colour they have. You edit it with a histogram, five curves and a set of presets.

**In this chapter**

- [What a transfer function is](#tf)
- [Window histogram and intensity window](#tf.histogram)
- [Curve editor](#tf.canvas) (under **Advanced**)
- [Channels](#tf-channels)
- [Linear and Smooth](#tf.interp.linear)
- [Presets](#tf.presets)
- [Load, Save, Import .tf and Reset](#tf.load)
- [How the transfer function works in each render mode](#tf-modes)
- [Facts and limits](#tf-limits)

<a id="tf"></a>
## What a transfer function is

**In short:** Each voxel has an intensity. The transfer function changes that intensity into a colour and an opacity. Change the curves to show or hide structures.

**Details**

A micro-CT volume holds one number for each voxel. A dense structure has a high number. A cavity has a low number. The 3D view must change each number into a colour and into an opacity. The transfer function does this.

The transfer function has five curves. Each curve is a line through control points. The horizontal axis of a curve is the intensity, from low (left) to high (right). The vertical axis is the value of the curve, from 0 (bottom) to 1 (top).

| Curve | What it controls |
|---|---|
| Opacity | How solid a voxel is. 0 is clear. 1 is fully solid. |
| Red, Green, Blue | The amount of each colour. |
| Luminance | The brightness. It multiplies the three colours. |

The final colour is (red, green, blue) multiplied by luminance. The final opacity is the opacity curve. The Render section has one more factor, **opacity**, that scales the whole opacity curve. See [Render](02-3d-view.md#render.opacity).

NOTE: The horizontal axis of the curves is the intensity **inside the intensity window**. The left end is the lower window handle. The right end is the upper window handle. Voxels below the lower handle use the left end of each curve. Voxels above the upper handle use the right end.

The section shows a list of presets and the window histogram. The curves and the buttons for files are under **Advanced**. For most work, a preset and the window are enough.

The picture shows the section as it looks after you open a dataset. The numbers in the table below it point to the controls.

![The Colours section with the preset list, the window histogram and the fold Advanced](img/03/tf-histogram.png)

*The **Colours** section after loading. The pointers show the window histogram (3), its **Log** box (1), the two window fields (2), the presets (4) and **Advanced** (5).*

<a id="tf.histogram"></a>
## Window histogram and intensity window

**In short:** The histogram in the section shows how many voxels have each intensity. Drag the two handles to set the intensity window. The 3D view and the slice image both use this window.

**Details**

The window histogram is a bar chart of the whole volume. Low intensities are on the left. The two vertical lines with round handles mark the lower and the upper end of the **intensity window**. Voxels below the window are treated as the lowest value. Voxels above it are treated as the highest value. The window gives more contrast to the range between the handles.

The window is shared. It is the same window as the **Window** slider in the Render section. It is also the window of the slice image. See [Slices](05-slice-view.md#slice.window).

When you open a dataset, the program sets the window automatically, from 0.5 % to 99.9 % of the histogram. If you move a handle yourself, the program keeps your window when you open the next dataset in the same session.

| No. | Control | Function |
|---|---|---|
| 1 | <a id="tf.log"></a>**Log** | Shows the histogram with a logarithmic height. Small peaks become visible. Default: off. |
| 2 | <a id="tf.window"></a>**Window** fields | The lower and the upper intensity of the window, in raw units. The text "of 255" or "of 65535" shows the highest raw value of the data. |
| 3 | Histogram with two handles | Drag a handle to move one end of the window. |

To move a handle with the mouse:

1. Put the pointer on a handle. The handle turns amber.
2. Drag the handle to the left or to the right.
3. Release the button.

The 3D view and the slice image change while you drag. You can also click a window field, type a number and press `Enter`. You can also drag a field left or right to change its number.

The two handles keep a minimum distance. For 8-bit data the distance is 1 raw unit. For 16-bit data it is about 131 raw units (0.2 % of the range). A handle cannot cross the other handle.

### Before and after: move the window handles

The first picture shows the volume with the automatic window (1 to 69 of 255). The second picture shows the window after you drag the lower handle to 20 and the upper handle to 51. The faint outer structure is now below the window and disappears. The dense structure gets more contrast.

![Before: automatic window. After: window 20 to 51. The container disappears and the dense structure becomes brighter.](img/03/tf-window-view.jpg)

*Moving the window handles. The transfer function is the same in both pictures (Greyscale).*

![The window histogram before and after the move: handles at 1 and 69, then at 20 and 51](img/03/tf-window-handles.png)

*The window histogram before and after the move.*

The next picture shows the **Log** box switched on. The bars of the high intensities, which were flat before, are now visible.

![The window histogram with the Log box on](img/03/tf-log.png)

*Log on: small peaks are easier to see.*

<a id="tf.canvas"></a>
## Curve editor

**In short:** Click **Advanced** to see the curve editor. Its large canvas shows one curve at a time. Click to add a point, drag a point to move it, double-click a point to delete it.

**Details**

The canvas shows the active curve as a thick line with round handles. The other four curves are drawn thin and dim, so that you can compare them. The grey bars behind the curves are the histogram of the intensity window. They use the same range as the horizontal axis of the canvas. A bar and a point at the same place show the same intensity. The first and the last point of a curve are the end points.

![The curve editor with a selected point. Pointers: canvas, colour strip, point fields](img/03/tf-canvas.png)

*The curve editor with the second point selected.*

| No. | Control | Function |
|---|---|---|
| 1 | Canvas | Shows the active curve. Click, drag and double-click here. |
| 2 | <a id="tf.preview"></a>Colour strip | Shows the colour and the opacity that all curves together give, from low to high intensity. A chequered pattern shows where the result is transparent. |
| 3 | <a id="tf.point"></a>**Point** fields | The exact **x** (intensity) and **y** (value) of the selected point. Four decimals. |

**Working with points**

| Action | Result |
|---|---|
| Click an empty place on the canvas | Adds a point there and selects it. |
| Click a point | Selects the point. |
| Drag a point | Moves the point. |
| Double-click a point, or right-click a point | Deletes the point. |
| Arrow keys, after a click on the canvas | Move the selected point by 0.005. With `Shift` the step is 0.05. |

The handle has a pick radius of 14 pixels. A click inside this radius selects the point. A click outside it adds a new point.

NOTE: A point cannot cross its neighbours. It stays between them, with a gap of at least 0.0001. The first and the last point only move up and down. Their **x** field is grey. You cannot delete them. A curve always keeps at least 2 points.

To set an exact value:

1. Click the point on the canvas. The **Point** fields show its numbers.
2. Click the **y** field.
3. Type a number from 0 to 1 and press `Enter`.

The program redraws the 3D view at once. The tooltip of the canvas gives the same short help.

![The tooltip of the curve editor](img/03/tf-tooltip.png)

*The tooltip of the canvas.*

<a id="tf-channels"></a>
## Channels

**In short:** Five buttons choose which curve you edit: **Opacity**, **Red**, **Green**, **Blue** and **Luminance**. Each curve has its own points.

**Details**

The row of channel buttons is below the **Point** fields. The active button is blue. When you change the channel, the program clears the point selection.

![The row of channel buttons, Linear, Smooth and Log histogram](img/03/tf-rows.png)

*The channel row (1), the Linear button (2), the Smooth button (3) and the Log histogram box (4).*

| Control | Function |
|---|---|
| <a id="tf.channel.opacity"></a>**Opacity** | Edit the opacity curve. High means opaque. |
| <a id="tf.channel.red"></a>**Red** | Edit the red curve. |
| <a id="tf.channel.green"></a>**Green** | Edit the green curve. |
| <a id="tf.channel.blue"></a>**Blue** | Edit the blue curve. |
| <a id="tf.channel.luminance"></a>**Luminance** | Edit the brightness curve. It multiplies all colours. |

### Before and after: lower the opacity at low values

Start with the **Hot metal** preset. Click the canvas at x = 0.35 near the bottom. Drag the new point to y = 0.02. The opacity of the middle intensities drops. The faint outer structure becomes more transparent and the dense inner structure shows better.

![Before: Hot metal. After: opacity lowered at the middle intensities.](img/03/tf-opacity-view.jpg)

*Opacity edit in the 3D view.*

![The opacity curve before and after the edit](img/03/tf-opacity-curve.png)

*The opacity curve before and after. The new point is Point 3 (x 0.35, y 0.02).*

### Before and after: add a colour point

Press **Reset**. Select **Blue**. Click the canvas at x = 0.4 near the bottom. The blue curve now stays at 0 until x = 0.4. The mid intensities lose their blue part and look yellow.

![Before: grey. After: the mid intensities are yellow.](img/03/tf-colour-view.jpg)

*Blue curve lowered. Red and green are unchanged.*

### Before and after: luminance

Press **Reset**. Select **Luminance**. Drag the first point (x = 0) down to y = 0.2. The low intensities get dark. The picture gets more contrast.

![Before: default. After: luminance lowered at the low intensities.](img/03/tf-luminance-view.jpg)

*Luminance edit. It changes brightness only, not opacity.*

<a id="tf.interp.linear"></a>
## Linear and Smooth

**In short:** **Linear** joins the points of the active curve with straight lines. **Smooth** joins them with a rounded line. The choice is for each curve.

**Details**

<a id="tf.interp.smooth"></a>**Smooth** uses a monotone curve. The line passes through every point. It never goes above the higher neighbour or below the lower neighbour, so it does not overshoot. A curve with fewer than 3 points looks the same in both modes.

<a id="tf.log-histogram"></a>The **Log histogram** box (default: on) draws the bars behind the curves with a logarithmic height. It is separate from the **Log** box of the window histogram.

![Before: Linear. After: Smooth. The sharp corners of the curve are rounded.](img/03/tf-smooth-curve.png)

*The same opacity points with Linear and with Smooth.*

![The 3D view with Linear and with Smooth](img/03/tf-smooth-view.jpg)

*The effect in the 3D view is small. It shows at soft edges.*

<a id="tf.presets"></a>
## Presets

**In short:** **Presets** replaces all five curves with a ready-made transfer function. Use it as a start and then edit the curves.

**Details**

The program has 13 presets. A preset replaces the whole transfer function. It does not change the intensity window.

![The list of presets, opened](img/03/tf-preset-list.png)

*The list **Preset**. It shows 8 names. Turn the wheel to see the others.*

To use a preset:

1. Click the list **Preset**. It shows the name of the preset in use.
2. Click a name. Turn the wheel to see the last names.
3. Look at the 3D view.

| Preset | Colours | Opacity | Good for |
|---|---|---|---|
| Greyscale | Black to white | Rises with intensity | A first look. |
| Inverted | White to black | Falls with intensity | Dark structures on a light picture. The empty box is opaque and white. |
| Bone | Ivory | Zero below 0.3, then rising | Dense structures. |
| Soft tissue | Pink | A bump at the low-middle intensities | Soft, low-density structures. |
| Hot metal | Black, red, yellow, white | Rises from 0.15 | Strong contrast. |
| Viridis-like | Purple to yellow | Low, rises slowly | Reading values by colour. |
| Cool-warm | Blue to red | Low, rises at the top | Two ends of a range. |
| Rainbow | Blue, cyan, green, yellow, red | Low, rises slowly | Reading values by colour. |
| X-ray film | White to black | Low, at most 0.35 | A summed, X-ray look. |
| Dense only | Black to white | Steps from 0 to 1 at 0.68 to 0.72 | The densest structure only. |
| One peak | Purple to yellow | One peak at 0.5 | One range of intensities. |
| Two peaks | Blue and yellow | Two peaks at 0.3 and 0.78 | Two ranges of intensities. |
| Translucent shell | Blue to red | Low, with a rise at 0.8 | Outer surfaces and inner structure together. |

NOTE: A preset that uses a colour map has 33 points on each colour curve. Greyscale from the list is one of these presets. The default transfer function, which **Reset** gives, has 2 points on each curve. For this reason Greyscale from the list and **Reset** give the same grey ramp but not the same points. A click on a colour curve changes a preset in a narrow range only.

### Before and after: Greyscale to Bone

![Before: Greyscale. After: Bone. Only the dense structure remains.](img/03/tf-preset-view.jpg)

*Greyscale and Bone on the same data and the same window.*

### Gallery

![Four presets on the same data: Bone, Soft tissue, Hot metal, Translucent shell](img/03/tf-gallery4.jpg)

*Four presets on the same data.*

![All 13 presets on the same data, in the order of the list](img/03/tf-gallery-all.jpg)

*All presets, from Greyscale (top left) to Translucent shell (bottom right).*

<a id="tf.load"></a>
## Load, Save, Import .tf and Reset

**In short:** **Load** and **Save** read and write a transfer function as a file. **Import .tf** reads a `.tf` file that another viewer saved. **Reset** goes back to the default.

**Details**

![The buttons Load, Save, Import .tf and Reset](img/03/tf-buttons.png)

*The button row under **Advanced**: Load (1), Save (2), Import .tf (3), Reset (4).*

| No. | Control | Function |
|---|---|---|
| 1 | **Load** | Reads a `.json` transfer function. A file dialog opens. |
| 2 | <a id="tf.save"></a>**Save** | Writes the transfer function to a `.json` file. The default name is `transfer.json`. |
| 3 | <a id="tf.import"></a>**Import .tf** | Reads a transfer function from a `.tf` file that another viewer saved. |
| 4 | <a id="tf.reset"></a>**Reset** | Sets all curves to the default: a grey ramp, opacity rising from 0 to 1, luminance 1. |

NOTE: The program opens native file dialogs. The manual describes them in words only.

**Load.** The file is JSON text. Each curve has a list of points and the word `Linear` or `Smooth`. The program repairs a file that is not clean. It sorts the points, limits them to 0 to 1 and adds missing end points. If the file is not valid, the program shows the message "Could not load the transfer function" and keeps the old curves.

**Save.** The file has the name of the transfer function and the five curves. Here is its shape (shortened):

```json
{
  "name": "Greyscale",
  "opacity":   { "points": [ { "x": 0.0, "y": 0.0 }, { "x": 1.0, "y": 1.0 } ], "interp": "Linear" },
  "red":       { "points": [ ... ], "interp": "Linear" },
  "green":     { "points": [ ... ], "interp": "Linear" },
  "blue":      { "points": [ ... ], "interp": "Linear" },
  "luminance": { "points": [ ... ], "interp": "Linear" }
}
```

**Import .tf.** A `.tf` file is a small binary file with four curves. Its format is not published. RVox reads it from the structure of sample files. Keep these limits in mind:

- RVox reads four curves: red, green, blue and opacity. The file has no luminance curve. RVox sets luminance to 1.
- One flag of each curve is taken as "smooth". This reading is a guess from a few sample files. If a curve looks too rounded or too angular, click **Linear** or **Smooth**.
- A file that does not match the known layout exactly is refused. The message is "Could not import the transfer function", followed by the reason.
- The intensity window is not part of the file. Set the window yourself.

### Before and after: Reset

![Before: Bone. After: Reset gives the default grey ramp.](img/03/tf-reset-view.jpg)

*Reset replaces the curves only. The window stays as it is.*

<a id="tf-modes"></a>
## How the transfer function works in each render mode

**In short:** Composite mode uses colour and opacity. The other four modes use only the colour. The opacity curve has no effect there.

**Details**

The render mode is set in the Render section. See [Mode](02-3d-view.md#render.mode).

| Mode | What the program does | Curves used |
|---|---|---|
| Composite | Adds up colour and opacity along each ray, from front to back. | Colour, luminance and opacity. |
| Max intensity (MIP) | Takes the highest intensity on the ray and shows its colour. Low values fade to the background. | Colour and luminance. |
| Min intensity | Takes the lowest intensity on the ray and shows its colour. There is no fade. | Colour and luminance. |
| Average (X-ray) | Takes the mean intensity on the ray and shows its colour. Low values fade to the background. | Colour and luminance. |
| Isosurface | Finds the first voxel at the **iso level**. The whole surface has the colour of that level. | Colour and luminance at the iso level. |

![The Hot metal preset in the five render modes](img/03/tf-modes.jpg)

*One transfer function (Hot metal) in the five render modes. Min intensity is black here: the lowest intensity on every ray is low, and Hot metal shows low values as black.*

An edit of the opacity curve in MIP mode changes nothing:

![MIP before and after an opacity edit: the two pictures are the same](img/03/tf-opacity-mip.jpg)

*The same opacity edit as above, in MIP mode. The two pictures are identical.*

<a id="tf-limits"></a>
## Facts and limits

- The curves work on the intensity inside the window. The histogram **behind the curves** shows the same range as the window. The window histogram shows the whole range. Move the window handles to change what the canvas shows.
- A curve has at least 2 points. The end points have x = 0 and x = 1.
- The program bakes the curves into a table each time you edit. The 3D view changes while you drag.
- Presets do not change the window. **Reset** does not change the window.
- A project file stores the transfer function. See [Save project](07-menus-and-tools.md#menu.file.save-project).

**See also**

- [Render section: mode, opacity, window](02-3d-view.md#render.mode)
- [Slices: the window and the colours of the 3D view](05-slice-view.md#slice.colours)
- [Tutorials](08-tutorials.md)
