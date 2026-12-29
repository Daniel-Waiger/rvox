# Movie and export

This chapter explains how to record a camera path in the **Movie** section and how to save pictures, movies and image sequences. The **Movie** section is in the group **Tools** of the **3D view** tab. The **Export** window saves the result.

**In this chapter**

- [The Movie section](#flight)
- [Keyframes](#flight-keyframes)
- [Scrub bar and playback](#flight.scrub)
- [Turntable and Clear](#flight.turntable)
- [Export window](#export)
- [Movie, image sequence and image](#export.kind.movie)
- [Overlays in exported pictures](#export-overlays)
- [Export finished](#export.done.play)
- [Playing a movie and Remote Desktop](#export-remote)

<a id="flight"></a>
## The Movie section

**In short:** The **Movie** section stores a camera path as keyframes. You play the path in the 3D view or you export it as a movie.

**Details**

A keyframe is a stored camera position and clipping at a time in the path. Between two keyframes the program moves the camera smoothly. The section is only on the **3D view** tab, and it is closed at first. The playback goes on when you fold the section. It stops when you select another tab.

**A wide timeline.** The side panel is narrow for a path with many keyframes. Turn on **View** > **Wide timeline**: the same controls then show below the 3D view, over its whole width.

![The Movie section with three keyframes and the second keyframe selected](img/04/flight-panel.png)

*The **Movie** section with **Advanced** open. The second keyframe is selected.*

| No. | Control | Function |
|---|---|---|
| 1 | <a id="flight.play"></a>**Play** / **Stop** | Starts and stops the playback. |
| 2 | <a id="flight.rewind"></a>**\|<** | Sets the playhead to 0 s. |
| 3 | **Add key**, **Turntable** | Make keyframes. See [Keyframes](#flight-keyframes) and [Turntable](#flight.turntable). |
| 4 | <a id="flight.scrub"></a>Scrub bar | Click or drag to move the playhead. The red line is the playhead. The line below the bar shows the time, the length of the path, the number of keyframes and the number of frames. |
| 5 | **Export movie** | Opens the [Export window](#export). |
| 6 | **Advanced** | Shows the controls below it. |
| 7 | **Update**, **Go**, **Remove** | Act on the selected keyframe. |
| 8 | <a id="flight.fps"></a>**fps** | The number of frames per second (1 to 120). |
| 9 | <a id="flight.loop"></a>**Loop** | Plays the path again when it ends. |
| 10 | **Export frames**, **Clear** | Save an image sequence, or delete all keyframes. |

The **Play** button is grey when the path has no length. **Update**, **Go** and **Remove** are grey when no keyframe is selected. **Export movie**, **Export frames** and **Clear** are grey when the path has no keyframe.

<a id="flight-keyframes"></a>
## Keyframes

**In short:** Move the camera, then click **Add key**. The program stores the camera, the clipping and the light. Add more keyframes to make a path.

**Details**

A keyframe stores:

- the camera: target point, rotation, distance, field of view and projection;
- the clipping: the clipping box and the cutting plane;
- the light: **Light** and all values of the **Lighting** group of the **Render** section.

Between two keyframes the light moves smoothly: the direction turns and the intensity and the other values change in a straight line. On or off, **Light moves with** and **Point light** change at the next keyframe.

A keyframe does **not** store the render mode, the transfer function, the intensity window or the background. These stay as they are for the whole movie.

A keyframe from an older project file, and the keyframes of a turntable, have no light. They leave the light as it is.

| Control | Function |
|---|---|
| <a id="flight.add-key"></a>**Add key** | Adds a keyframe with the current camera, clipping and light. The first keyframe is at 0 s. A later keyframe is at the playhead. If a keyframe is within 0.05 s of the playhead, the new keyframe goes 1 s after the last keyframe. |
| <a id="flight.update"></a>**Update** | Replaces the selected keyframe with the current camera, clipping and light. The time stays. |
| <a id="flight.go"></a>**Go** | Moves the camera to the selected keyframe and sets its clipping and light. |
| <a id="flight.remove"></a>**Remove** | Deletes the selected keyframe. |
| <a id="flight.marker"></a>Keyframe marker | A diamond on the scrub bar. Click it to select the keyframe and go to it. Drag it to change its time. |

To make a path of three keyframes:

1. Turn the volume to the first view.
2. Click **Add key**. The program adds a keyframe at 0 s.
3. Turn the volume to the second view.
4. Click **Add key**. The new keyframe is at 1 s.
5. Turn the volume to the third view.
6. Click **Add key**. The new keyframe is at 2 s.
7. Click **Play**. The camera follows the path.

A marker moves only between its two neighbours. It cannot pass them. A new keyframe less than 1 ms from another one replaces that one.

### Before and after: the path

The pictures show the path of the steps above at 0, 0.5, 1, 1.5 and 2 s. The keyframes are at 0, 1 and 2 s: the front view, the isometric view and the top view. The frames between the keyframes are calculated.

![Five frames of a path from the front view, over the isometric view, to the top view](img/04/flight-path.jpg)

*The camera path with three keyframes, at five times.*

How the program calculates the frames between two keyframes:

- The rotation takes the shortest turn.
- The target point follows a smooth curve through the keyframes.
- The distance changes in a way that looks even when you zoom.
- A keyframe that you add by hand eases in and out. The speed is lower near the keyframe.
- The projection and the on or off state of the cutting plane come from the keyframe that the path leaves.

With one keyframe the camera does not move.

### Before and after: the clipping is stored

The first keyframe has the whole volume. For the second keyframe the clipping box keeps only the lower half. During the playback the upper half is cut away.

![Three frames: whole volume, halfway, upper half cut away](img/04/flight-clip.jpg)

*A keyframe stores the clipping box. The cut moves with the time.*

CAUTION: When you move the playhead, the camera changes to the path. Your own camera moves are lost if you do not store them in a keyframe. Click **Update** to keep a change.

<a id="flight-scrub-details"></a>
## Scrub bar and playback

**In short:** Click or drag the scrub bar to see the path at a time. **Play** shows the path in real time. **Loop** repeats it.

**Details**

The scrub bar is longer than the path by 25 %. The shortest bar is 1.25 s. The tick marks are 1 s apart. A click on the bar moves the playhead and stops the playback. **Play** from the end of the path starts at 0 s. Without **Loop** the playback stops at the end. With **Loop** it starts again.

The time line shows the number of frames that an export writes. A path that does not loop has a frame at each end: the length in seconds multiplied by **fps**, plus one frame. A looped path has the length multiplied by **fps**. It leaves out the last frame, because that frame is the same as the first. A path of 2 s at 30 fps shows 61 frames. A looped path of 6 s at 30 fps shows 180 frames.

The **fps** value is also the frame rate of the exported movie.

<a id="flight.turntable"></a>
## Turntable and Clear

**In short:** **Turntable** makes a path of one full turn around the volume. **Clear** deletes all keyframes.

**Details**

| Control | Function |
|---|---|
| **Turntable** | Replaces all keyframes with a turn of 360 degrees in 6 s around the scan axis (Z). It starts at the current camera. It uses 7 keyframes, 60 degrees apart, with constant speed. **Loop** is on. The current clipping is copied to all keyframes. The **fps** value stays. |
| <a id="flight.export-movie"></a>**Export movie** | Opens the **Export** window for a movie. |
| <a id="flight.export-frames"></a>**Export frames** | Opens the **Export** window for an image sequence. |
| <a id="flight.clear"></a>**Clear** | Deletes all keyframes and sets the playhead to 0 s. The **fps** value stays. |

CAUTION: **Turntable** replaces the keyframes that you made. There is no undo. Use **Save project** first if you want to keep them.

![Four frames of a turntable at 0, 90, 180 and 270 degrees](img/04/flight-turntable.jpg)

*A turntable, at 0 s, 1.5 s, 3 s and 4.5 s.*

To make a turntable of a different length, use the command line (`rvox turntable`, with `--seconds`). See [Command line](07-menus-and-tools.md#cli).

<a id="export"></a>
## Export window

**In short:** The **Export** window saves the 3D view as an image, a movie or an image sequence. Open it with **File > Export screenshot...** or **File > Export movie / frames...**, or with the buttons of the flight recorder.

**Details**

The window has three types, a size, and a button that opens a file dialog. The window opens at the top left of the program window. You can move it.

![The Export window, Movie type, with pointers](img/04/export-window-movie.png)

*The Export window, Movie type.*

| No. | Control | Function |
|---|---|---|
| 1 | Type | <a id="export.kind.image"></a>**Image**: one picture. <a id="export.kind.movie"></a>**Movie**: a movie file. The file dialog offers MP4 and AVI. MP4 is the default. <a id="export.kind.frames"></a>**Image sequence**: one file for each frame. The **i** button opens this manual. |
| 2 | <a id="export.size"></a>Size | The width and the height in pixels, 16 to 16384. |
| 3 | <a id="export.preset"></a>Size presets | **1280x720**, **1920x1080** and **3840x2160**. |
| 4 | <a id="export.fps"></a>**Frames per second** | The frame rate of the movie or the sequence. It is the **fps** value of the **Movie** section. |
| 5 | <a id="export.frames"></a>Frames and length | The number of frames and the length of the path. A warning shows when the path is empty. |
| 6 | <a id="export.quality"></a>**Movie quality** or **JPEG quality** | A slider from 40 to 100 (default 90). A high value gives a larger file. The slider is **Movie quality** for **Movie**. For **Image sequence** it shows only when the format is JPEG, as **JPEG quality**. **Image** has no slider. |
| 7 | <a id="export.go"></a>Go button | Opens a file dialog. After you choose a file or a folder, the export starts. |

The text at the bottom of the window says: "Overlays enabled in the View menu are burned into the output."

NOTE: The program renders the export at the size that you set. The size does not need to match the window. The picture shows the same view, with the same camera. A wide size shows more at the sides.

The export uses the render settings of the Render section: mode, transfer function, window, lighting, background and quality. For a movie or a sequence, only the camera and the clipping come from the keyframes.

An export needs the GPU and the full-resolution data. While the low-resolution preview is on, the program shows: "Wait until the full-resolution data has loaded before exporting."

### Image

**In short:** **Image** saves one picture of the current 3D view.

**Details**

The size is set to the size of the 3D view in pixels when you open the window from **File > Export screenshot...**. The file dialog offers PNG (default `rvox.png`), TIFF, JPEG and BMP. The format comes from the file name extension. A JPEG has quality 90. The picture has no transparency.

![The Export window, Image type](img/04/export-window-image.png)

*The Image type has no frame rate and no quality.*

### Image sequence

**In short:** **Image sequence** saves each frame of the path as a file in a folder.

**Details**

You choose an empty folder. The files are `frame_00000.png`, `frame_00001.png` and so on. The **Format** list offers PNG, TIFF and JPEG. <a id="export.format"></a>For JPEG the **JPEG quality** slider sets the quality. For PNG and TIFF the window has no quality slider. Use an image sequence for work that needs no loss, or for a size above the limit of MP4.

![The Export window, Image sequence type, with the Format list set to JPEG and the JPEG quality slider](img/04/export-window-frames.png)

*The Image sequence type with the format JPEG. The pointers show the type (1), the size (2), the frame rate (3), the Format list (4), the JPEG quality slider (5) and the start button (6).*

### Movie

**In short:** **Movie** saves the path as one file. Use MP4 for most cases. Use AVI when a program needs a Motion JPEG file.

**Details**

The file dialog offers "MP4 movie (H.264)" and "AVI movie (Motion JPEG)". The default name is `rvox.mp4`. The format comes from the extension. A name without an extension gets `.mp4`. Any extension other than `.avi` gives an MP4 file.

| Property | MP4 | AVI |
|---|---|---|
| Coding | H.264, made by the video encoder in Windows | Motion JPEG: each frame is a JPEG picture |
| Size of the file | Small. The size follows the quality slider | Larger (3 times in the test below) |
| Largest picture | 4096 x 2304 pixels | No set limit |
| Largest file | No limit | About 1.9 GB |
| Plays in a web browser | Yes | No |
| Good for | Sharing, slides, the web | Editing programs that need Motion JPEG |

A test with the example data (180 frames, 1280 x 720 pixels, 30 fps, quality 90) gave a file of 4.3 MB as MP4 and 14.4 MB as AVI.

How the **Movie quality** slider acts:

- For AVI it is the JPEG quality of each frame.
- For MP4 it sets the bit rate. The bit rate is about 0.2 bits for each pixel at quality 90. It is lower for a lower value. The limits are 0.5 and 120 Mbit/s.

The limits in detail:

- An odd width or height is cut by 1 pixel to the next even number.
- An MP4 needs at least 16 x 16 pixels. A larger size gives the message "MP4 (H.264) movies are limited to 4096x2304 pixels ... choose a smaller size or export an image sequence".
- An AVI stops when the file would pass about 1.9 GB. The message is "AVI size limit (~1.9 GB) reached after N frames; finish the movie and start a new file". The file that is written so far is valid.
- A path without keyframes gives the message "the animation has no keyframes; add keyframes or create a turntable first".

To export a movie:

1. Make a path. Use **Turntable** or **Add key**.
2. Click **Export movie**. The **Export** window opens.
3. Set the size, the frame rate and the quality.
4. Click **Choose file and start...**.
5. Choose a name and a folder. Click **Save**.

The program renders the frames while you work. The status bar shows "Exporting frame n/N" and a **Cancel export** button. A cancel finishes the file with the frames that exist. The window "Export finished" opens at the end.

<a id="export-overlays"></a>
## Overlays in exported pictures

**In short:** An exported picture has the bounding box, the axes and the scale bar if they are on in the **View** menu.

**Details**

The program draws the overlays into the picture. The overlays are the bounding box (thin white lines), the axes (a small X, Y and Z gizmo at the bottom left) and the scale bar (at the bottom right, with a length such as "5 mm"). The scale bar length is correct for the voxel size of the data. The overlays follow the camera of each frame in a movie.

![Overlays on and off in the 3D view](img/04/export-overlays-pair.png)

*Left: all overlays on. Right: all overlays off. An exported picture shows the same overlays.*

The next picture is a real export of the example data (command line, `rvox render`). All three overlays are in the file.

![An exported picture with the bounding box (1), the axes (2) and the scale bar (3)](img/04/export-overlays.png)

*An exported picture. The pointers show the bounding box (1), the axes (2) and the scale bar (3).*

NOTE: The overlays use the program drawing, not the screen drawing. Lines and letters look a little different from the screen. The command `rvox render` has no option to switch the overlays off. In the window, use **View > Bounding box**, **Axes** and **Scale bar**. See [View menu](07-menus-and-tools.md#menu.view).

<a id="export.done.play"></a>
## Export finished

**In short:** When a movie or a sequence is ready, the window **Export finished** opens. It has **Play in web browser**, **Show in folder** and **Close**.

**Details**

The window shows a line such as "180 frames, 4.3 MB, 5.4 s -> path". The native file dialogs and this window cannot be shown in a picture made by a script. The window has these buttons:

| Control | Function |
|---|---|
| **Play in web browser** | Plays the movie in your web browser. It shows only for MP4. |
| <a id="export.done.show"></a>**Show in folder** | Opens the folder of the new file in Windows Explorer, with the file selected. For an image sequence it opens the folder. |
| <a id="export.done.close"></a>**Close** | Closes the window. |

For an AVI file the window shows: "AVI files need a media player. Export as MP4 to watch the movie in a web browser."

<a id="export-remote"></a>
## Playing a movie and Remote Desktop

**In short:** Windows Media Player can fail over Remote Desktop. The program plays an MP4 in your web browser, which always works.

**Details**

In some Remote Desktop sessions Windows Media Player cannot play video. It then shows an error about a sound device. The error is misleading. A web browser plays the same H.264 file.

When you click **Play in web browser**, the program writes a small page into the folder `rvox-player` in your temporary folder. The page holds the movie with controls. It plays at once, in a loop and without sound. Then the program opens the page in your default web browser. The same function is in the **File** menu: **Play last movie in web browser**. On the command line use `rvox play movie.mp4`.

An AVI file cannot play in a browser. The program refuses with the message "web browsers cannot play avi files; export the movie as MP4 instead".

**See also**

- [3D view: camera, clipping and render settings](02-3d-view.md)
- [Colours](03-transfer-function.md)
- [File menu: export items and projects](07-menus-and-tools.md#menu.file)
- [Tutorial: a movie of the data](08-tutorials.md)
