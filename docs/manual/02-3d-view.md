# The 3D view

This chapter explains the **3D view** tab. It shows how to move the volume with the mouse and what each setting of the **Render**, **Clipping**, **Crop region** and **Camera** sections does. Each setting that changes the picture has a before and after picture of the same specimen.

## In this chapter

- [Mouse and keyboard](#viewport)
- [Tools and the mouse](#tools-and-the-mouse)
- [Render section](#render)
- [Clipping section](#clip)
- [Crop region section](#crop)
- [Camera section](#camera)

All pictures in this chapter, except those of the crop region, use the example dataset (2016 x 2016 x 878 voxels, 7.08 µm). They use the **Hot metal** preset unless the text says other. See [Presets](03-transfer-function.md#tf.presets). A pair of pictures differs in one setting only.

<a id="viewport"></a>
## Mouse and keyboard

**In short:** Drag with the left button to turn the volume. Drag with the right button to move it. Turn the wheel to zoom. Double-click to fit the volume to the window.

**Details**

All mouse actions work in the 3D picture of the **3D view** tab. The picture follows your hand at once. While you move, the program draws at a lower quality. A sharp picture follows when you stop. See [Quality while moving](#render.interactive-quality).

| Action | Result |
|---|---|
| <a id="viewport.orbit"></a>Left drag | Turns the volume around its centre. See [Orbit](#orbit). |
| <a id="viewport.pan"></a>Right drag or middle drag | Moves the volume. See [Pan](#pan). |
| <a id="viewport.zoom"></a>Wheel | Zooms toward the pointer. See [Zoom](#zoom). |
| <a id="viewport.fit"></a>Double-click, or `F` | Frames the whole volume. See [Fit](#fit). |
| <a id="viewport.carve"></a>`Shift` + left drag on a box face | Pushes the face in and cuts into the volume. `Shift` + double-click undoes the cuts. See [Carving](#carving). |
| <a id="viewport.light"></a>`L` + left drag | Moves the light. The volume does not turn. See [Move the light](#move-the-light). |
| Left drag on a handle of a crop region | Moves, resizes or turns the region. See [Handles](#handles). |
| Hold `Space` + left drag, while a tool is on | Turns the volume. The tool stays on. See [Tools and the mouse](#tools-and-the-mouse). |
| <a id="viewport.drop"></a>Drop a folder or a file on the window | Opens it as a dataset. A dark layer with **Drop to open** appears while the files are over the window. |

| Key | Result |
|---|---|
| `F` | Fits the volume. It works where the 3D picture shows, and not while you type in a field. |
| `Ctrl` + `O` | Opens the folder window. |
| `Esc` | Stops the active tool, so that the mouse moves the view again. Without a tool, it cancels a load that runs. |
| `Ctrl` + `1`, `Ctrl` + `2`, `Ctrl` + `3` | Selects the tab **3D view**, **Slices** or **Analysis**. |

A drop works on all tabs. A project file (`.json`) opens as a project. See [Open a dataset](01-get-started.md#open-a-dataset).

### Tools and the mouse

**In short:** A tool takes the left mouse button: it measures, paints, picks or draws an outline. One tool is on at a time. `Esc` stops it. Hold `Space` to move the view without leaving the tool.

**Details**

These are the tools:

| Tool | Where |
|---|---|
| **Line**, **Freehand**, **Polygon**, **Magic wand** | **Slices** tab, section **Measure** |
| **Freeform** (the outline of a crop region) | **3D view** tab, section **Crop region** |
| **Brush**, **Eraser**, **Wipe line** | **Analysis** tab, step **2 Train** |
| **Wand**, **Spray**, **Erase** | **Analysis** tab, step **4 Count** |

The rules are the same for all tools:

1. Only one tool is on. A new tool switches the old one off.
2. A tool goes off when you select another tab, when you open another step of the analysis, and when you open the section of another tool. The mouse then moves the view again.
3. When you fold the section or the step of the tool itself, the tool stays on.
4. `Esc` always stops the tool. When a text field, a menu or a dialog is open, `Esc` closes that first.
5. While you hold `Space`, a left drag moves the view: it turns the volume, or it moves the slice image. Release `Space` to use the tool again. A polygon that you started stays.

You always see which tool is on. The status bar shows its name in the colour of its section. A round mark with a small picture of the tool is beside the pointer when the pointer is over the picture.

### Orbit

**In short:** Drag with the left button to turn the volume. Use it to look at the volume from all sides.

**Details**

A drag across the full width of the 3D picture turns the volume by 360 degrees. A drag to the right turns it about the vertical axis of the screen. A drag down turns it about the horizontal axis of the screen. The turn has no limit, and there is no roll.

![Two 3D views: the start view and the view after a left drag to the right and up](img/02/mouse-orbit.jpg)

*Before: the start view. After: a left drag to the right and a little up.*

To turn the volume:

1. Put the pointer on the 3D picture.
2. Press the left button and keep it down.
3. Move the pointer. The volume turns with the pointer.
4. Release the button.

NOTE: A drag that starts with `Shift` held does not turn the volume. See [Carving](#carving).

### Pan

**In short:** Drag with the right or the middle button to move the volume on the screen.

**Details**

The point of the volume under the pointer stays under the pointer. The turn of the camera does not change.

![Two 3D views: the start view and the view after a right drag to the upper right](img/02/mouse-pan.jpg)

*Before: the start view. After: a right drag to the upper right.*

### Zoom

**In short:** Turn the wheel to zoom. The point under the pointer stays under the pointer.

**Details**

Turn the wheel away from you to zoom in. Turn it towards you to zoom out. The camera stops at 0.02 and at 50 times the longest edge of the volume. The scale bar changes with the zoom. In the orthographic projection the zoom changes the height of the visible area.

![Two 3D views: the start view and the view after five wheel notches towards the upper right of the specimen](img/02/mouse-zoom.jpg)

*Before: the start view. After: five wheel notches. The scale bar changes from 5 mm to 2 mm.*

### Fit

**In short:** Double-click or press `F` to frame the whole volume. The turn of the camera stays.

**Details**

Fit puts the centre of the volume in the middle of the picture. It sets the distance so that the volume fits in any turn, with a margin of 10 %. **Fit** in the **Camera** section does the same.

![Two 3D views: a zoomed view and the view after a double-click](img/02/mouse-fit.jpg)

*Before: the volume is zoomed in. After: a double-click.*

### Move the light

**In short:** Hold `L` and drag with the left button to move the light. The volume does not turn. Use it to show a shape with its shading.

**Details**

The place of the pointer gives the direction of the light, as on the [light ball](#render.light.ball). The middle of the 3D picture is a light from your side. The large circle and the area outside it give a light from the side.

While you hold `L`, a marker shows the light. It is a small sun on a line from the middle of the picture. An empty sun is a light behind the specimen. The text at the top says when the light has no effect.

To move the light:

1. Hold `L`. The marker appears.
2. Press the left button on the 3D picture and keep it down.
3. Move the pointer. The shading follows.
4. Release the button and then `L`.

NOTE: `L` does not work while you type in a field, and not together with `Shift` or `Ctrl`. A dataset must be open.

<a id="render"></a>
## Render section

**In short:** The **Render** section sets how the program draws the volume: the mode, the quality, the opacity, the light, the background and the overlays.

**Details**

The section is open at first. All changes act at once. The program saves the quality settings for the next start. The loaded dataset is not changed. The controls 6 to 11 are under **Advanced**.

![The Render section with eleven numbered controls](img/02/render-section.png)

*The **Render** section with **Advanced** open.*

| No. | Control | Function |
|---|---|---|
| 1 | **Mode** | The way the program combines the voxels on a ray. See [Mode](#render.mode). |
| 2 | **quality** | The number of samples on a ray. See [Quality](#render.quality). |
| 3 | **opacity** | A factor for the opacity. See [Opacity](#render.opacity). |
| 4 | **Light** | Switches the light on or off. See [Lighting](#render.lighting). |
| 5 | **Advanced** | Shows the controls below it. |
| 6 | **Sampling** | **Nearest** or **Linear**. See [Sampling](#render.sampling). |
| 7 | **Window** | The intensity range of the picture. See [Window](#render.window). |
| 8 | **Lighting** | The group of the light controls. See [Lighting](#render.lighting). |
| 9 | **Background** | The group with the two background colours. See [Background](#render.background). |
| 10 | **Jitter**, **Box**, **Axes**, **Scale bar** | See [Jitter](#render.jitter) and [Overlays](#overlays). |
| 11 | **Quality while moving** | The quality during a move. See [Quality while moving](#render.interactive-quality). |

### Mode

<a id="render.mode"></a>
**In short:** The mode sets what the picture shows. **Composite** shows colour and opacity. **Max intensity (MIP)** shows the brightest voxel on each ray. Use **Composite** for most work.

**Details**

For each pixel the program sends a ray through the volume and combines the voxel values on the ray. The five modes combine them in different ways. The transfer function gives the colour in all modes.

![Six 3D views: composite, max intensity, average, isosurface and two views of the min intensity mode](img/02/render-modes.jpg)

*The five modes. The mode **Min intensity** has two pictures: the whole volume, and the volume cut to a slab.*

| Mode | What the picture shows | Opacity and light | Use it to |
|---|---|---|---|
| **Composite** | The colour and the opacity of the transfer function, added along the ray from front to back. The ray stops when the picture is 99 % opaque. | Uses both. | See surfaces and the inner structure with depth. |
| **Max intensity (MIP)** | The largest value on the ray. Values below the window show the background. | Ignores both. | Find dense structures. The picture has no depth cue. |
| **Min intensity** | The smallest value on the ray. The picture is opaque. | Ignores both. | Find cavities and low values inside dense material. |
| **Average (X-ray)** | The mean of all values on the ray. Values below the window show the background. | Ignores both. | Make a picture like an X-ray. |
| **Isosurface** | The first point where the value reaches the **iso level**. The whole surface has one colour. | Uses the light. Ignores the opacity. | Show one surface with its shape. |

CAUTION: In **Min intensity** mode a ray that crosses only air shows the colour for the lowest value. The picture of the whole example volume is empty with **Hot metal** and grey with **Bone**. The program gives no hint. Cut the volume to a slab inside the specimen first. See [Clipping box](#clip.box).

To change the mode:

1. Click the **Mode** list.
2. Select a mode.

### Iso level

<a id="render.iso"></a>
**In short:** **iso level** sets the value of the surface in **Isosurface** mode. A low value shows a larger surface. A high value shows only dense parts.

**Details**

The slider has the range 0 to 1. The default is 0.5. The value is relative to the window. The slider only shows in **Isosurface** mode.

![The Render section in Isosurface mode with the iso level slider](img/02/render-iso-level.png)

*The **iso level** slider (1) shows only in **Isosurface** mode.*

| No. | Control | Function |
|---|---|---|
| 1 | **iso level** | The value of the surface, 0 to 1. |

![Two 3D views in Isosurface mode: iso level 0.25 on the left and iso level 0.75 on the right](img/02/render-iso-level-pair.jpg)

*Before: **iso level** 0.25. After: **iso level** 0.75.*

### Sampling

<a id="render.sampling"></a>
**In short:** **Linear** blends neighbour voxels and gives a smooth picture. **Nearest** shows each voxel as a block. The default is **Linear**.

**Details**

The difference is only visible when a voxel is larger than a pixel of the screen. This happens when you zoom in. **Nearest** shows the real data without smoothing. **Linear** smooths the blocks. The light uses the same setting.

![Two close views of the edge of the specimen: linear sampling above and nearest sampling below](img/02/render-sampling.jpg)

*Before: **Linear**. After: **Nearest**. The camera is zoomed in 36 times.*

### Quality

<a id="render.quality"></a>
**In short:** **quality** sets how many samples the program takes on each ray. A low value is fast and noisy. A high value is slow and sharp. The slider range is 0.25 to 4.

**Details**

The value 1 means one sample for each voxel along the ray. The value 0.25 means one sample for four voxels. The value 4 means four samples for each voxel. At most 3072 samples are taken on a ray. A very long ray at a high quality gets fewer samples than the value says. The program corrects the opacity for the step size, so the colours stay the same.

![Two close views of the specimen: quality 0.25 on the left and quality 4 on the right](img/02/render-quality.jpg)

*Before: **quality** 0.25 (noisy, thin fibres missing). After: **quality** 4.*

NOTE: The program uses the quality that you set when it draws a still picture and in an export. It uses [Quality while moving](#render.interactive-quality) during a move.

### Opacity

<a id="render.opacity"></a>
**In short:** **opacity** multiplies the opacity of the transfer function. Use it to make the volume more transparent or more solid. The range is 0 to 4. The default is 1.

**Details**

A value below 1 shows the inner structure. A value above 1 makes thin layers solid. The slider works in **Composite** mode only.

![Three 3D views: opacity 0.3, opacity 1 and opacity 3](img/02/render-opacity.jpg)

*From left to right: **opacity** 0.3, 1 (default) and 3.*

### Window

<a id="render.window"></a>
**In short:** **Window** is the range of voxel values that the picture shows. Values below the lower end and above the upper end do not add detail. Use it to hide noise or to show a weak structure.

**Details**

The two sliders **min** and **max** have the range 0 to 1. The value is a fraction of the largest value of the data type. For 8-bit data, 0.271 is the value 69. The two ends keep a gap of 0.001.

The program stretches the transfer function over the window. A voxel at **min** gets the left end of the transfer function. A voxel at **max** gets the right end.

When a dataset loads, the program sets the window from 0.5 % to 99.9 % of the histogram. After you change the window, the program keeps your values. The window histogram of the section **Colours** and the **Window** of the **Slice view** section are the same window. See [Colours](03-transfer-function.md#tf.histogram).

![Three 3D views: the automatic window, a window that starts higher and a window that ends lower](img/02/render-window.jpg)

*From left to right: **min** 0.004 and **max** 0.271 (automatic), **min** 0.08, and **max** 0.12.*

### Lighting

<a id="render.lighting"></a>
**In short:** **Lighting** adds shading. It makes surfaces look solid. You set the brightness and the place of the light. The light works in **Composite** and **Isosurface** mode. It is on at first.

**Details**

The program takes the direction of a surface from the change of the values around a point. Light shades the surface with that direction. Switch the light on or off with **Light**. The other controls are under **Advanced**: click the group name **Lighting** to open or close the group.

The colour of a point is the sum of three parts:

- **ambient** is the same on all surfaces.
- **diffuse** is strongest where a surface faces the light.
- **specular** is the small bright reflection.

**intensity** is the brightness of the light source. It multiplies the **diffuse** and **specular** parts. It does not change the **ambient** part.

![Two 3D views: lighting off on the left and lighting on on the right](img/02/render-lighting.jpg)

*Before: **Light** off. After: **Light** on.*

| Control | Range and default | Function |
|---|---|---|
| <a id="render.light.enabled"></a>**Light** | on | Switches the light on or off. The sliders are grey when it is off. |
| <a id="render.light.ambient"></a>**ambient** | 0 to 1, 0.35 | A constant light on all surfaces. A high value reduces the contrast. |
| <a id="render.light.diffuse"></a>**diffuse** | 0 to 1, 0.70 | Light that depends on the angle between the surface and the light. It gives the shape. |
| <a id="render.light.specular"></a>**specular** | 0 to 1, 0.25 | The strength of the bright highlights. |
| <a id="render.light.shininess"></a>**shininess** | 1 to 128, 24 | The size of the highlights. A high value gives small highlights. |
| <a id="render.light.azimuth"></a>**azimuth** | -180° to 180°, 16.7° | The direction of the light to the left or right. 0° is the direction of the viewer. A positive value is to the right. |
| <a id="render.light.elevation"></a>**elevation** | -90° to 90°, 21° | The direction of the light up or down. A positive value lights from above. |
| <a id="render.light.intensity"></a>**intensity** | 0 to 3, 1 | The brightness of the light source. 0 leaves only the **ambient** light. |
| <a id="render.light.ball"></a>Light ball | | A round picture of a ball. The bright spot shows where the light comes from. Drag on the ball to move the light. |
| <a id="render.light.presets"></a>**Headlight**, **Top left**, **Side** | | Ready-made directions. **Headlight** is from your side. **Side** is from the right, almost along the surface. |
| <a id="render.light.reset"></a>**Reset** | | Sets all light values back to the start values. **Light** does not change. |
| <a id="render.light.space"></a>**Light moves with** | **Camera**, **Specimen**; **Camera** | What the light is fixed to. |
| <a id="render.light.point"></a>**Point light** | off | Puts the light at a point near the volume. |
| <a id="render.light.distance"></a>**distance** | 0.6 to 10, 2 | The distance of the point light from the centre of the volume. It is grey when **Point light** is off. |

To type a value, click the number in the slider box, type the value and press `Enter`.

**The direction of the light**

The sliders **azimuth** and **elevation**, the light ball and the three presets set the same direction. They show the light as you see it now. You can also [move the light](#move-the-light) in the 3D picture.

The light ball shows the side of a ball that faces you. A drag outside the ball gives a light from the side. For a light behind the specimen, set **azimuth** above 90° or below -90°. The ball then shows a ring in place of the spot.

To set the light with the ball:

1. Click **Advanced** in the **Render** section, then open the **Lighting** group.
2. Press the left button on the light ball.
3. Drag until the bright spot is where you want the light.
4. Release the button.

**Light moves with**

- **Camera**: the light turns with your view. A shape keeps the same lighting from all sides.
- **Specimen**: the light stays fixed on the specimen. When you turn the view, you see the lit side and the dark side.

The picture does not change at the moment you select one of the two. With **Specimen**, the sliders and the ball change while you turn the view.

**Point light**

A far light has parallel rays: all parts get light from the same direction. A point light is near the volume, so each part gets light from a different direction. **azimuth** and **elevation** give the direction from the centre of the volume to the point. The distance 1 is the longest edge of the volume. The brightness does not decrease with the distance. At a distance below 0.9 the light can be inside the box of the volume.

**Limits**

- The light has no effect in **Max intensity (MIP)**, **Min intensity** and **Average (X-ray)** mode.
- The light makes no cast shadows.
- A project file stores the light. A keyframe of a movie stores it too: during playback and in a movie the light moves smoothly from one keyframe to the next. A keyframe from an older project file, and a turntable, do not set the light: the light stays as it is.

The command line can set the direction and the intensity. See [Command line](07-menus-and-tools.md#cli).

The pictures show the **Isosurface** mode, because shading is easy to see on a surface. Each row changes one slider.

![Nine pictures of the specimen with different ambient, diffuse and specular values](img/02/render-light-a.jpg)

*Rows: **ambient** 0, 0.35 and 1. **diffuse** 0, 0.70 and 1. **specular** 0, 0.25 and 1.*

![Nine pictures of the specimen with different shininess, azimuth and elevation values](img/02/render-light-b.jpg)

*Rows: **shininess** 6, 24 and 128 (with **specular** 1). **azimuth** -80°, 16.7° and 80°. **elevation** -70°, 21° and 70°.*

### Background

<a id="render.background"></a>
**In short:** **Background** sets the colours behind the volume. The background is a gradient from the top colour to the bottom colour. The default is black.

**Details**

Click the group name to open the group. It has two colour boxes. A click on a box opens a colour picker.

| Control | Function |
|---|---|
| <a id="render.background.top"></a>**Top** | The colour at the top edge of the picture. |
| <a id="render.background.bottom"></a>**Bottom** | The colour at the bottom edge of the picture. |

![Three 3D views with a black background, a blue gradient and a white background](img/02/render-background.jpg)

*From left to right: black (default), a gradient from dark blue to near black, and white.*

NOTE: Modes with a transparent look (**Composite**, **MIP** and **Average**) show the background through the volume.

### Jitter

<a id="render.jitter"></a>
**In short:** **Jitter** moves the start of each ray by a small random amount. It hides stripe patterns on surfaces. It is on at first.

**Details**

Without **Jitter**, all rays start on the same grid. Then thin stripes (a "wood-grain" pattern) can appear, mostly at a low quality. With **Jitter** the stripes turn into fine noise. Increase **quality** to reduce the noise.

![Two close views of the specimen at quality 0.25: jitter off on the left and jitter on on the right](img/02/render-jitter.jpg)

*Before: **Jitter** off. After: **Jitter** on. Both are at **quality** 0.25.*

### Overlays

**In short:** **Box**, **Axes** and **Scale bar** draw help marks on top of the picture. They do not change the data.

**Details**

<a id="render.box"></a>
**Box** draws the box around the volume in grey. When the clipping box is smaller than the volume, **Box** also draws the clipping box in orange. When **Box** is off, the program does not draw either box.

<a id="render.axes"></a>
**Axes** draws three short lines in the bottom left corner. X is red, Y is green and Z is blue. The lines turn with the camera. A line that points away from you is thinner and darker.

<a id="render.scale-bar"></a>
**Scale bar** draws a bar in the bottom right corner. Its length is a round value (1, 2 or 5 times a power of ten) near one fifth of the width of the picture. The text gives the length in nm, µm or mm. The length is correct at the distance of the centre of the picture. In the perspective projection, parts that are nearer look larger.

The same three switches are in the **View** menu. Exported images show the overlays that are on.

![Four 3D views: all overlays on, the box off, the axes off and the scale bar off](img/02/render-overlays.jpg)

*Top left: all overlays on. Then: **Box** off, **Axes** off and **Scale bar** off.*

### Quality while moving

<a id="render.interactive-quality"></a>
**In short:** **Quality while moving** is the quality that the program uses while you move the view. A low value keeps the picture fast. The range is 0.1 to 2 and the default is 0.5.

**Details**

The program uses this value, or **quality**, whichever is lower. It uses it while you turn, move or zoom, for 0.18 seconds after the last movement, and while a movie plays. When the 3D view has more than one million pixels, the program also draws it at 60 % of the width and height while you move. A sharp picture follows when you stop.

![Two close views of the specimen: the draft picture while the pointer moves and the sharp picture after it stops](img/02/render-moving.jpg)

*Before: the picture while a left drag runs, with the slider at 0.10. After: the picture after the drag, at **quality** 1.*

<a id="clip"></a>
## Clipping section

**In short:** The **Clipping** section cuts away parts of the volume. A clipping box keeps one block. A cutting plane removes everything on one side of a plane. You can also carve into the volume with the mouse.

**Details**

The section is closed at first. Clipping changes the picture only. The loaded volume stays the same, and the measurements are not affected. Both cuts work together. A keyframe of a movie stores them. See [Movie and export](04-flight-recorder-and-export.md). The controls 7 to 10 are under **Advanced**.

![The Clipping section with ten numbered controls and the cutting plane switched on](img/02/clip-section.png)

*The **Clipping** section with the cutting plane switched on and **Advanced** open.*

| No. | Control | Function |
|---|---|---|
| 1 | Label **Clipping box** | Names the three ranges. See [Clipping box](#clip.box). |
| 2 | **X (columns)** | The range of columns that stays visible. |
| 3 | **Y (rows)** | The range of rows that stays visible. |
| 4 | **Z (slices)** | The range of slices that stays visible. |
| 5 | **Reset box** | Shows the whole volume again. |
| 6 | **Cutting plane** | Switches the plane on or off. See [Cutting plane](#clip.plane). |
| 7 | **Normal** | The six buttons that set the direction of the plane. |
| 8 | **From view** | Sets the plane to face the viewer. |
| 9 | **offset** | The position of the plane. |
| 10 | **Flip** | Removes the other side of the plane. |

### Clipping box

<a id="clip.box"></a>
**In short:** The clipping box keeps only the part of the volume inside the box. Use it to look into the volume or to remove a part that blocks the view.

**Details**

The three rows set the box in fractions of the volume. 0 is the first voxel. 1 is the last voxel. For the example, X 0.55 is at column 1109 of 2016. Each row has a **min** slider and a **max** slider. They keep a gap of 0.001. The orange box in the 3D picture shows the clipping box.

| Control | Function |
|---|---|
| <a id="clip.x"></a>**X (columns)** | The lowest and the highest column that stays visible. |
| <a id="clip.y"></a>**Y (rows)** | The lowest and the highest row that stays visible. |
| <a id="clip.z"></a>**Z (slices)** | The lowest and the highest slice that stays visible. |
| <a id="clip.reset"></a>**Reset box** | Sets all ranges to 0 and 1. The button is grey when the box is full. |

![The Clipping section with X max 0.55 and Z max 0.70](img/02/clip-section-box.png)

*The ranges after the change: X from 0 to 0.55 and Z from 0 to 0.70.*

![Two 3D views: the full volume and the volume cut by a clipping box](img/02/clip-box.jpg)

*Before: the full volume. After: X from 0 to 0.55 and Z from 0 to 0.70. The orange lines show the clipping box.*

To cut with the box:

1. Open the **Clipping** section.
2. Drag a **min** or **max** slider, or type a value in its number box.
3. Look at the orange box in the 3D picture. The cut face shows the inside of the volume.

### Carving

**In short:** Hold `Shift` and drag a face of the box with the left button. The face moves in and cuts into the volume. `Shift` + double-click undoes all cuts.

**Details**

Carving moves a face of the clipping box with the mouse. It changes the same ranges as the sliders. The result is in the **Clipping** section.

To carve into the volume:

1. Hold `Shift`. An orange face of the box lights up under the pointer.
2. Press the left button on the lit face and keep it down.
3. Move the pointer. The face follows. A text at the top shows the cut, for example **Cut Z max at 2.39 mm (38%)**.
4. Release the button and then `Shift`. The picture is sharp again.

The program picks the face that the ray under the pointer enters first. A face at an angle follows the pointer along its direction on the screen. A face that you see head-on (almost flat to the screen) cannot follow the pointer. For this face, drag **up** to push it in and **down** to pull it out.

![Two 3D views: the lit face of the box with Shift held and the same view during the drag with the cut text](img/02/carve-steps.jpg)

*Before: `Shift` held, the pointer on a face. After: during the drag. The text at the top shows the cut.*

![Two 3D views: the volume before and after carving the top face](img/02/carve.jpg)

*Before: the full volume. After: the top face pushed in.*

![Two 3D views from the top: before carving and after a Shift drag upwards on the top face](img/02/carve-headon.jpg)

*Before: the top view of the volume. After: a `Shift` + drag upwards on the top face, which you see head-on.*

Observe these limits:

- A drag with `Shift` that starts outside the box does nothing. It does not turn the volume.
- You cannot pick a face when the camera is inside the box.
- A face cannot come closer to the opposite face than 0.5 % of the volume.
- `Shift` + double-click resets the clipping box. It does not switch off the cutting plane.

### Cutting plane

<a id="clip.plane"></a>
**In short:** The cutting plane removes everything on one side of a flat plane. Use it to cut the volume open at any angle.

**Details**

Select **Cutting plane** to switch it on. Its controls are under **Advanced**. They are grey while the plane is off. The plane stands in the space of the volume. It does not move when you turn the camera. The program removes the points on the side where the normal points.

| Control | Range | Function |
|---|---|---|
| <a id="clip.plane.axis"></a>**Normal** | +X, -X, +Y, -Y, +Z, -Z | The direction of the normal along one axis of the volume. The text **n = (x, y, z)** shows the normal. |
| <a id="clip.plane.from-view"></a>**From view** | | Makes the normal point to the viewer and puts the plane through the centre of the picture. It also switches the plane on. The program removes everything that is nearer than the centre. |
| <a id="clip.plane.offset"></a>**offset** | -1 to 1 | The distance of the plane from the centre of the volume along the normal. The longest edge of the volume is 1. |
| <a id="clip.plane.flip"></a>**Flip** | | Removes the other side of the plane. The plane does not move. |

![Three 3D views: no cutting plane, the plane from the view and the flipped plane](img/02/clip-plane.jpg)

*From left to right: no plane, after **From view**, and after **Flip**.*

To cut the volume open from your point of view:

1. Turn the volume to the view that you want.
2. Open the **Clipping** section and select **Cutting plane**.
3. Click **Advanced**, then click **From view**. The program removes the near half of the volume.
4. Move the **offset** slider to cut more or less.
5. Click **Flip** to remove the far half instead.

<a id="crop"></a>
## Crop region section

**In short:** A crop region marks a part of the volume with a box, a cylinder or an outline that you draw. You can turn the region. The program saves the part as a scan of its own: a substack. The original scan does not change.

**Details**

Use a crop region when you want to analyse one part of a large scan alone. A scan can have many regions. Each region has a name. You can save all of them together.

The section is closed at first. The pictures of this section show the built-in phantom: a ball with a rod, a cube and a dense ball in it.

The controls 9 to 14 are under **Advanced**.

![The Crop region section with fourteen numbered controls and a cylinder with the name Rod](img/02/crop-section.png)

*The **Crop region** section with two regions and **Advanced** open. The cylinder **Rod** is selected.*

| No. | Control | Function |
|---|---|---|
| 1 | **Add** | Adds a region. See [Add a region](#add-a-region). |
| 2 | <a id="crop.undo"></a>**Undo** | Takes back the last change of the regions. The program keeps 50 changes. One drag of a handle is one change. |
| 3 | <a id="crop.list"></a>List of regions | Shows all regions of the scan. Click a region to select it. The other regions show as thin lines in the 3D view. |
| 4 | <a id="crop.name"></a>**Name** | The name of the region. The folder of the substack gets this name. |
| 5 | <a id="crop.remove"></a>**Remove** | Removes the selected region from the list. |
| 6 | <a id="crop.show"></a>**Show regions and handles** | Shows the regions in the 3D view. When it is off, a drag in the 3D view cannot change a region. |
| 7 | **Voxels** | Shows or hides the outside of the region. See [Look at the inside only](#look-at-the-inside-only). |
| 8 | **Save substack...**, **Save all...** | Saves one region or all regions. See [Save a substack](#save-a-substack). |
| 9 | <a id="crop.unit"></a>**Lengths in** | Shows positions and lengths in voxels of the loaded volume, or in µm. |
| 10 to 13 | Number fields | Set the region exactly. See [Set the region with numbers](#set-the-region-with-numbers). |
| 14 | Buttons | Fit or turn the region with one click. See [Fit and align](#fit-and-align). |

The line below the number fields shows the size of the substack in voxels and in bytes. When the scan is loaded at a reduced resolution and the program can read the slice files again, the line shows two sizes: the size from the loaded volume and the size at full resolution.

A crop region is not a clipping box. Clipping changes the picture only. It does not change what the program saves.

NOTE: **File** > **Save project...** stores the regions with the view. When you open another dataset, the regions of the old dataset go away. They come back when you open the old dataset again, until you close the program.

### Add a region

<a id="crop.add"></a>
**In short:** Click **Box** or **Cylinder** to add a region that you change with the handles. Click **Freeform** to draw an outline.

**Details**

| Control | Function |
|---|---|
| <a id="crop.add.box"></a>**Box** | Adds a box. It has the size of the clipping box. When nothing is clipped, it has half the size of the volume. |
| <a id="crop.add.cylinder"></a>**Cylinder** | Adds a cylinder along the Z axis, in the same place. |
| <a id="crop.add.freeform"></a>**Freeform** | Lets you draw an outline in the 3D view. |
| <a id="crop.redraw"></a>**Draw again** | Draws a new outline for the selected freeform region. The region keeps its name. |

**Freeform** cuts along a line that you draw. You look at the volume and draw the line around the part that you want. The program pushes the outline through the volume, away from you. The region holds all that you see inside the outline, at each depth. It starts at the near side of the volume and ends at the far side. When you use a clipping box, the region starts and ends at the clipping box.

To draw an outline:

1. Turn the volume until you see the part from a good side.
2. Click **Freeform**. The pointer becomes a cross in the 3D view.
3. Press the left button and drag a line around the part.
4. Release the button. The program joins the end of the line to its start and adds the region.
5. Turn the volume to look at the region from another side.
6. The region goes through the whole volume along the view, and the status line says so. To make it shorter, drag the square handles at the two ends, or set [Near, far limit](#crop.depth).

`Esc` stops the drawing. While **Freeform** is on, you can turn the wheel to zoom, drag with the right button to move the volume, and hold `Space` and drag to turn it. **Freeform** goes off when you open the section **Measure** or **Movie**, or another tab.

![Two 3D views: an outline on the ball during the drawing, and the cut-out part from another side](img/02/crop-freeform.jpg)

*Before: the outline during the drag. After: the region from another side, with **Only inside**.*

With the perspective projection, the lines from your eye spread with the depth. The region is then wider at its far end. For sides that are parallel, set **Projection** to **Orthographic** before you draw. See [Projection](#camera.projection).

### Handles

<a id="viewport.crop"></a>
**In short:** Drag a square to move a side. Drag the round handle in the centre to move the region. Drag a coloured ring to turn the region.

**Details**

![A box in the 3D view with three numbered handles: the centre, a side and the knob of a ring](img/02/crop-handles.jpg)

*The handles of a box.*

| No. | Handle | Function |
|---|---|---|
| 1 | Round handle with a cross | Moves the region in the plane of the screen. |
| 2 | Square | Moves one side. The opposite side stays in its place. |
| 3 | Knob on a ring | Turns the region about one of its axes. You can also drag any other part of the ring. |

The red ring turns about the X axis of the region, the green ring about Y and the blue ring about Z. The thin part of a ring is behind the region. During a drag, a text at the top shows the new value.

![Two 3D views: a box with three rings, and the box during the drag of the green ring](img/02/crop-turn.jpg)

*Before: a box. After: during the drag of the green ring. The text at the top shows the turn.*

| Action | Result |
|---|---|
| Drag a square of a cylinder side | Changes the diameter. The axis stays in its place. |
| Drag a square at the end of a cylinder | Changes the length. |
| Drag a square of a freeform side | Makes the outline wider or narrower. |
| `Ctrl` + drag a ring | Turns in steps of 15°. |
| `Ctrl` + drag a square | Moves the whole region along this axis. Its size does not change. |

Observe these limits:

- A square is not shown when its axis points at you. Turn the volume a little to see it.
- A side cannot come closer to the opposite side than two voxels.
- The centre of the region stays in the volume. The sides can go out of the volume.
- The sides of a box that is not turned move in steps of one voxel.
- `Shift` + drag cuts with the clipping box, also when the pointer is on a handle.

### Set the region with numbers

**In short:** Type numbers when you want an exact region, or the same region again.

**Details**

To type a value, click the number, type the value and press `Enter`. You can also drag on a number.

| Control | Function |
|---|---|
| <a id="crop.centre"></a>**Centre X, Y, Z** | The position of the centre of the region. It starts at the corner of the first voxel. |
| <a id="crop.size"></a>**Size X, Y, Z** | The three edges of a box. For a cylinder the row is **Diameters, length**. For a freeform region it is **Width, height** of the outline, in the middle of its depth. |
| <a id="crop.circular"></a>**Circular** | Cylinder only. Keeps the two diameters equal. |
| <a id="crop.depth"></a>**Near, far limit** | Freeform only. Where the region starts and ends along the direction in which you looked. 0 is the middle of the volume. |
| <a id="crop.angles"></a>**Turn X, Y, Z** | Three angles from -180° to 180°. The program turns the region about the X axis of the volume, then about the Y axis, then about the Z axis. |

### Fit and align

**In short:** Use these buttons to give the region a known size or direction with one click.

**Details**

| Control | Function |
|---|---|
| <a id="crop.fit-volume"></a>**Fit to volume** | Makes the region as large as the volume and removes the turn. |
| <a id="crop.fit-clip"></a>**Fit to clip box** | Makes the region equal to the clipping box and removes the turn. The button is grey when nothing is clipped. |
| <a id="crop.align-view"></a>**Align to view** | Turns the edges of the region to the edges of the screen, by the shortest way. The size stays the same. |
| <a id="crop.reset-turn"></a>**Reset turn** | Sets the three angles to 0. |

A freeform region keeps its outline and its direction with the two **Fit** buttons. Only its near and far limits change.

To mark a long part that lies at an angle:

1. Turn the volume until the long part is level on the screen.
2. Click **Box**. Then click **Align to view**.
3. Drag the round handle to the part.
4. Drag the squares until the box holds the part.
5. Turn the volume by a quarter and correct the depth in the same way.

### Look at the inside only

<a id="crop.look"></a>
**In short:** Select **Only inside** to see what the program saves, before you save it.

**Details**

| Choice | The 3D view shows |
|---|---|
| **All** | All voxels. |
| **Dim outside** | The outside of the selected region is faint. In the render modes other than **Composite**, the outside is hidden. |
| **Only inside** | Only the voxels in the selected region. |

![Three 3D views of one box: all voxels, a faint outside and only the inside](img/02/crop-look.jpg)

*From left to right: **All**, **Dim outside** and **Only inside**. The picture follows when you drag a handle.*

A clipping box or a cutting plane also cuts this picture. The program saves the whole region, also the part that the clipping hides. Exported pictures and movies show the same choice as the 3D view.

NOTE: The tools that pick objects by hand (**Analysis** tab, step **4 Count**) do not know this choice. They also find voxels that **Only inside** hides. Use the clipping box to keep them away from a part.

### Save a substack

<a id="crop.save"></a>
**In short:** Click **Save substack...** to save the selected region as a scan of its own.

**Details**

<a id="crop.save-all"></a>**Save all...** saves each region of the list, one after the other. Each region gets its own folder.

![The Save substack window for a turned region of a scan that is loaded at half its resolution, with three numbered controls](img/02/crop-window.png)

*The window for a turned region. The volume was loaded at half the resolution of the scan.*

| No. | Control | Function |
|---|---|---|
| 1 | <a id="crop.window.resolution"></a>Resolution | Reads the slice files again at full resolution, or cuts the substack from the loaded volume. You see this choice only when the program loaded the scan at a reduced resolution. The window starts with the full resolution. |
| 2 | <a id="crop.window.voxels"></a>Voxels of a turned region | Turns the substack with the region, or keeps the original voxels. You see this choice only when a region is turned. |
| 3 | <a id="crop.window.start"></a>**Choose folder and save...** | Opens the folder window and starts the save. |
| | <a id="crop.window.close"></a>**Close** | Closes the window. The program saves nothing. |

The program finds the voxels of the substack in one of these ways:

| Region | Choice | Voxels of the substack |
|---|---|---|
| Not turned, or turned by 90°, 180° or 270° | none | Copied. The values are the same as in the source. |
| Turned by another angle | **Turn the substack with the region** | The slices lie along the region. The voxel size stays the same. The program calculates each voxel from the 8 voxels around its position (trilinear interpolation). |
| Turned by another angle | **Keep the original voxels** | Copied. The substack is the smallest upright box around the region. |

Voxels outside of the shape have the value 0. Voxels outside of the volume also have the value 0. The sides of a region that is not turned go to the nearest border between two voxels.

To save a substack:

1. Select the region in the list.
2. Click **Save substack...**. The window shows the size of the substack.
3. Select the resolution and the voxels, when the window shows these choices.
4. Click **Choose folder and save...** and select a folder. A bar shows the progress.
5. Click **Open the substack** in the window that opens, or click **Close**.

<a id="crop.cancel"></a>**Cancel** next to the progress bar stops the save. The program deletes the folder that is not complete. With **Save all...**, the substacks that are complete stay.

The program makes a new folder with the name of the region. When the name is taken, the new folder gets a number, for example `Rod-2`. The folder holds:

- the slices as TIFF files, with the bit depth of the scan (8 or 16 bit);
- a short log file with the voxel size;
- `crop-info.json`: the name of the scan, and the shape, the centre, the size, the angles and the choices. With these numbers you can make the same region again.

![The Substack saved window with the size of the substack and three buttons](img/02/crop-done.png)

*The window after a save.*

| Control | Function |
|---|---|
| <a id="crop.done.open"></a>**Open the substack** | Loads the substack in place of the scan, whole and at full resolution. See below. |
| <a id="crop.done.show"></a>**Show in folder** | Opens the folder of the substack. |
| <a id="crop.done.add"></a>**Add to the project** | Adds the saved substacks to the analysis project as scans. You see it only when a project is open. See [Analysis](09-analysis.md). |
| <a id="crop.done.close"></a>**Close** | Closes the window. The substacks stay on the disk. |

**The load step for a substack.** You load a large scan at a reduced resolution with **Decimation** in [Load options](01-get-started.md#load). A substack is small, so **Open the substack** loads it at full resolution (1/1) and without a region of interest. The status line says so. The change is for this load only: **Load options** stay as you set them, for your large scans. **Reload with these options** uses **Load options** again. A scan that you open in another way, also a scan of a project, is loaded with **Load options**. Set **Decimation** to **1** before you open a substack in the project. The steps **Train** and **Count** of the analysis warn when the loaded scan is reduced. A substack that is larger than the graphics card can hold is loaded with **Load options**, and the status line says so.

Observe these limits:

- The full-resolution choice needs a scan of slice files. For one volume file, the window shows only that the substack has the resolution of the loaded volume.
- For a turned region at full resolution, the program reads the upright box around the region into the memory. When the free memory is too small, the program stops with a message. Select **Keep the original voxels** then: the program reads the box in parts.
- When the voxels of a volume file have three different edges, the substack is one NRRD file in place of the slices. A turned region then gets voxels with equal edges, of the size of the smallest edge.

<a id="camera"></a>
## Camera section

**In short:** The **Camera** section turns the camera to a standard view, fits the volume and sets the projection and the field of view.

**Details**

The section is closed at first. The same functions are in the **View** menu. See [Menus and tools](07-menus-and-tools.md). The **field of view** is under **Advanced**.

![The Camera section with six numbered controls](img/02/camera-section.png)

*The **Camera** section.*

| No. | Control | Function |
|---|---|---|
| 1 | **Front**, **Back**, **Left**, **Right**, **Top**, **Bottom** | Turn the camera to the six side views. |
| 2 | **Iso** | Turns the camera to a view from the front, the right and above. |
| 3 | **Slice** | Looks along the slice direction, like a slice image. |
| 4 | **Fit** | Frames the whole volume. |
| 5 | **Projection** | **Perspective** or **Orthographic**. |
| 6 | **field of view** | The opening angle of the camera. |

### Standard views

**In short:** A standard view turns the camera to a fixed direction. The button turns the camera only. It keeps the distance and the centre. Click **Fit** to frame the volume.

**Details**

The axes are the axes of the dataset. X goes along the columns of a slice image. Y goes along the rows, down in the slice image. Z goes along the stack of slices.

| Button | Looks along | Screen right | Screen up |
|---|---|---|---|
| <a id="camera.view.front"></a>**Front** | +Y (the viewer is at -Y) | +X | +Z |
| <a id="camera.view.back"></a>**Back** | -Y (the viewer is at +Y) | -X | +Z |
| <a id="camera.view.left"></a>**Left** | +X (the viewer is at -X) | -Y | +Z |
| <a id="camera.view.right"></a>**Right** | -X (the viewer is at +X) | +Y | +Z |
| <a id="camera.view.top"></a>**Top** | -Z (the viewer is at +Z) | +X | +Y |
| <a id="camera.view.bottom"></a>**Bottom** | +Z (the viewer is at -Z) | +X | -Y |
| <a id="camera.view.iso"></a>**Iso** | From the front, the right and above | | +Z side |
| <a id="camera.view.slice"></a>**Slice** | +Z | +X | -Y |
| <a id="camera.view.fit"></a>**Fit** | Does not turn the camera | | |

**Fit** puts the centre of the volume in the middle of the picture and sets the distance. It is the same as a double-click in the picture. See [Fit](#fit).

![Eight 3D views of the specimen: front, back, left, right, top, bottom, iso and slice, each followed by Fit](img/02/camera-views.jpg)

*The eight standard views. Each view is followed by **Fit**.*

NOTE: **Slice** and **Bottom** give the same view. The menu **View** > **Standard views** calls **Slice** "Slice direction".

### Projection

<a id="camera.projection"></a>
**In short:** **Perspective** shows depth: near parts look larger. **Orthographic** keeps parallel lines parallel. Use **Orthographic** to compare sizes. The default is **Perspective**.

**Details**

In the orthographic projection, parallel edges of the box stay parallel and all parts of the same size look the same size. The zoom changes the height of the visible area, not the distance of the camera.

![Two close 3D views: perspective on the left and orthographic on the right](img/02/camera-projection.jpg)

*Before: **Perspective**. After: **Orthographic**. The camera is close, so the edges of the box show the difference.*

### Field of view

<a id="camera.fov"></a>
**In short:** **field of view** is the vertical opening angle of the camera. A large angle shows more and makes the perspective stronger. The range is 5° to 120° and the default is 30°.

**Details**

A small angle looks like a view through a telescope: little perspective, large magnification. A large angle looks like a wide-angle lens. The value also sets the visible height in the orthographic projection. To type a value, click the number in the slider box, type the value and press `Enter`.

![Two 3D views: field of view 15 degrees and field of view 90 degrees, each followed by Fit](img/02/camera-fov.jpg)

*Before: 15°, then **Fit**. After: 90°, then **Fit**. **Fit** moves the camera closer for the large angle, so the perspective is stronger.*

## See also

- [Get started](01-get-started.md) for the window, the loading and the load options.
- [Colours](03-transfer-function.md) for colour and opacity, presets and the histogram window.
- [Movie and export](04-flight-recorder-and-export.md) to record camera and clipping keyframes and to export pictures.
- [Slices](05-slice-view.md) for flat slices.
- [Menus and tools](07-menus-and-tools.md) for the **View** menu.
- [Tutorials](08-tutorials.md) for complete examples.
