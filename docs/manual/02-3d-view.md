# The 3D view

This chapter explains the **3D view** tab. It shows how to move the volume with the mouse and what each setting of the **Render**, **Clipping** and **Camera** sections does. Each setting that changes the picture has a before and after picture of the same specimen.

## In this chapter

- [Mouse and keyboard](#viewport)
- [Render section](#render)
- [Clipping section](#clip)
- [Camera section](#camera)

All pictures in this chapter use the example dataset (2016 x 2016 x 878 voxels, 7.08 µm). They use the **Hot metal** preset of the transfer function unless the text says other. See [Transfer function](03-transfer-function.md#tf.presets). A pair of pictures differs in one setting only.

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
| <a id="viewport.drop"></a>Drop a folder or a file on the window | Opens it as a dataset. A dark layer with **Drop to open** appears while the files are over the window. |

| Key | Result |
|---|---|
| `F` | Fits the volume. It works on the **3D view** tab, and not while you type in a field. |
| `Ctrl` + `O` | Opens the folder window. |
| `Esc` | Cancels a load that runs. |
| `Ctrl` + `1`, `Ctrl` + `2` | Selects the **3D view** tab or the **Slice view** tab. |

A drop works on both tabs. A project file (`.json`) opens as a project. See [Open a dataset](01-get-started.md#open-a-dataset).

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

The section is open at first. All changes act at once. The program saves the quality settings for the next start. The loaded dataset is not changed.

![The Render section with thirteen numbered controls](img/02/render-section.png)

*The **Render** section. The **Lighting** and **Background** groups are open.*

| No. | Control | Function |
|---|---|---|
| 1 | **Mode** | The way the program combines the voxels on a ray. See [Mode](#render.mode). |
| 2 | **Sampling** | **Nearest** or **Linear**. See [Sampling](#render.sampling). |
| 3 | **quality** | The number of samples on a ray. See [Quality](#render.quality). |
| 4 | **opacity** | A factor for the opacity. See [Opacity](#render.opacity). |
| 5 | **Window** | The intensity range of the picture. See [Window](#render.window). |
| 6 | **Lighting** | The group of the light controls. See [Lighting](#render.lighting). |
| 7 | **Enabled** | Switches the light on or off. |
| 8 | Four sliders | **ambient**, **diffuse**, **specular** and **shininess**. |
| 9 | Two sliders | **azimuth** and **elevation**: the direction of the light. |
| 10 | **Background** | The group with the two background colours. See [Background](#render.background). |
| 11 | **Jitter** | Hides stripe patterns. See [Jitter](#render.jitter). |
| 12 | **Box**, **Axes**, **Scale bar** | The overlays. See [Overlays](#overlays). |
| 13 | **Quality while moving** | The quality during a move. See [Quality while moving](#render.interactive-quality). |

NOTE: The **Lighting** group has more controls than this picture shows. See [Lighting](#render.lighting).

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

When a dataset loads, the program sets the window from 0.5 % to 99.9 % of the histogram. After you change the window, the program keeps your values. The **Window** of the transfer function histogram and the **Window** of the **Slice view** section are the same window. See [Transfer function](03-transfer-function.md#tf.histogram).

![Three 3D views: the automatic window, a window that starts higher and a window that ends lower](img/02/render-window.jpg)

*From left to right: **min** 0.004 and **max** 0.271 (automatic), **min** 0.08, and **max** 0.12.*

### Lighting

<a id="render.lighting"></a>
**In short:** **Lighting** adds shading. It makes surfaces look solid. You set the brightness and the place of the light. The light works in **Composite** and **Isosurface** mode. It is on at first.

**Details**

The program takes the direction of a surface from the change of the values around a point. Light shades the surface with that direction. Click the group name to open or close the group.

The colour of a point is the sum of three parts:

- **ambient** is the same on all surfaces.
- **diffuse** is strongest where a surface faces the light.
- **specular** is the small bright reflection.

**intensity** is the brightness of the light source. It multiplies the **diffuse** and **specular** parts. It does not change the **ambient** part.

![Two 3D views: lighting off on the left and lighting on on the right](img/02/render-lighting.jpg)

*Before: **Enabled** off. After: **Enabled** on.*

| Control | Range and default | Function |
|---|---|---|
| <a id="render.light.enabled"></a>**Enabled** | on | Switches the light on or off. The sliders are grey when it is off. |
| <a id="render.light.ambient"></a>**ambient** | 0 to 1, 0.35 | A constant light on all surfaces. A high value reduces the contrast. |
| <a id="render.light.diffuse"></a>**diffuse** | 0 to 1, 0.70 | Light that depends on the angle between the surface and the light. It gives the shape. |
| <a id="render.light.specular"></a>**specular** | 0 to 1, 0.25 | The strength of the bright highlights. |
| <a id="render.light.shininess"></a>**shininess** | 1 to 128, 24 | The size of the highlights. A high value gives small highlights. |
| <a id="render.light.azimuth"></a>**azimuth** | -180° to 180°, 16.7° | The direction of the light to the left or right. 0° is the direction of the viewer. A positive value is to the right. |
| <a id="render.light.elevation"></a>**elevation** | -90° to 90°, 21° | The direction of the light up or down. A positive value lights from above. |
| <a id="render.light.intensity"></a>**intensity** | 0 to 3, 1 | The brightness of the light source. 0 leaves only the **ambient** light. |
| <a id="render.light.ball"></a>Light ball | | A round picture of a ball. The bright spot shows where the light comes from. Drag on the ball to move the light. |
| <a id="render.light.presets"></a>**Headlight**, **Top left**, **Side** | | Ready-made directions. **Headlight** is from your side. **Side** is from the right, almost along the surface. |
| <a id="render.light.reset"></a>**Reset** | | Sets all light values back to the start values. **Enabled** does not change. |
| <a id="render.light.space"></a>**Light moves with** | **Camera**, **Specimen**; **Camera** | What the light is fixed to. |
| <a id="render.light.point"></a>**Point light** | off | Puts the light at a point near the volume. |
| <a id="render.light.distance"></a>**distance** | 0.6 to 10, 2 | The distance of the point light from the centre of the volume. It is grey when **Point light** is off. |

To type a value, click the number in the slider box, type the value and press `Enter`.

**The direction of the light**

The sliders **azimuth** and **elevation**, the light ball and the three presets set the same direction. They show the light as you see it now. You can also [move the light](#move-the-light) in the 3D picture.

The light ball shows the side of a ball that faces you. A drag outside the ball gives a light from the side. For a light behind the specimen, set **azimuth** above 90° or below -90°. The ball then shows a ring in place of the spot.

To set the light with the ball:

1. Open the **Lighting** group.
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
- A project file stores the light. A keyframe of the flight recorder stores it too: during playback and in a movie the light moves smoothly from one keyframe to the next. A keyframe from an older project file, and a turntable, do not set the light: the light stays as it is.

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

The program uses this value, or **quality**, whichever is lower. It uses it while you turn, move or zoom, for 0.18 seconds after the last movement, and while the flight recorder plays. When the 3D view has more than one million pixels, the program also draws it at 60 % of the width and height while you move. A sharp picture follows when you stop.

![Two close views of the specimen: the draft picture while the pointer moves and the sharp picture after it stops](img/02/render-moving.jpg)

*Before: the picture while a left drag runs, with the slider at 0.10. After: the picture after the drag, at **quality** 1.*

<a id="clip"></a>
## Clipping section

**In short:** The **Clipping** section cuts away parts of the volume. A clipping box keeps one block. A cutting plane removes everything on one side of a plane. You can also carve into the volume with the mouse.

**Details**

The section is closed at first. Clipping changes the picture only. The loaded volume stays the same, and the measurements are not affected. Both cuts work together. The flight recorder stores them in a keyframe. See [Flight recorder and export](04-flight-recorder-and-export.md).

![The Clipping section with ten numbered controls and the cutting plane switched on](img/02/clip-section.png)

*The **Clipping** section with the cutting plane switched on.*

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

Select **Cutting plane** to switch it on. The controls below are grey while the plane is off. The plane stands in the space of the volume. It does not move when you turn the camera. The program removes the points on the side where the normal points.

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
3. Click **From view**. The program removes the near half of the volume.
4. Move the **offset** slider to cut more or less.
5. Click **Flip** to remove the far half instead.

<a id="camera"></a>
## Camera section

**In short:** The **Camera** section turns the camera to a standard view, fits the volume and sets the projection and the field of view.

**Details**

The section is open at first. The same functions are in the **View** menu. See [Menus and tools](07-menus-and-tools.md).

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
- [Transfer function](03-transfer-function.md) for colour and opacity, presets and the histogram window.
- [Flight recorder and export](04-flight-recorder-and-export.md) to record camera and clipping keyframes and to export pictures.
- [Slice view](05-slice-view.md) for flat slices.
- [Menus and tools](07-menus-and-tools.md) for the **View** menu.
- [Tutorials](08-tutorials.md) for complete examples.
