# Tutorials

This chapter has 13 written tutorials, one for each video. Tutorials 1 to 4 show the viewer, and Tutorials 5 to 12 are one course about the analysis. Tutorial 13 is about updates, sharing and speed.

NOTE: **New RVox 0.4.0 tutorials are coming next week (4 to 10 January 2027).**

In this chapter:
[The 13 tutorials](#tutorial.list) -
[Before you start](#before-you-start) -
[1](#tutorial.1) -
[2](#tutorial.2) -
[3](#tutorial.3) -
[4](#tutorial.4) -
[5](#tutorial.5) -
[6](#tutorial.6) -
[7](#tutorial.7) -
[8](#tutorial.8) -
[9](#tutorial.9) -
[10](#tutorial.10) -
[11](#tutorial.11) -
[12](#tutorial.12) -
[13](#tutorial.13) -
[See also](#see-also)

<a id="tutorial.list"></a>
## The 13 tutorials

| No. | Tutorial | Video | Example data | Do first |
|---|---|---|---|---|
| 1 | [Look at a dataset](#tutorial.1) | 2:35 | `specimen_01` | none |
| 2 | [Measure a structure](#tutorial.2) | 2:32 | `specimen_01` | 1 |
| 3 | [Make a movie](#tutorial.3) | 2:05 | `specimen_01` | 1 |
| 4 | [Light in the 3D view](#tutorial.4) | 1:56 | `specimen_02` | 1 |
| 5 | [Make an analysis project](#tutorial.5) | 3:03 | `specimen_03`, `specimen_04`, `specimen_05` | 1 |
| 6 | [Train a classifier](#tutorial.6) | 4:05 | project `particle_study`, `specimen_03` | 5 |
| 7 | [Check a classifier](#tutorial.7) | 4:23 | project `particle_study` | 6 |
| 8 | [The prediction in 3D](#tutorial.8) | 3:23 | project `particle_study` | 6 |
| 9 | [Count with a classifier](#tutorial.9) | 3:56 | project `particle_study` | 6 |
| 10 | [Count all scans and review](#tutorial.10) | 3:42 | project `particle_study`, with `specimen_06` to `specimen_14` added | 9 |
| 11 | [Pick and count by hand](#tutorial.11) | 3:03 | `specimen_05` | 1 |
| 12 | [Compare groups](#tutorial.12) | 4:05 | project `particle_study`, 12 scans | 9 and 10 |
| 13 | [Updates, sharing and speed](#tutorial.13) | 2:14 | project `particle_study` | 5 |

Do the tutorials in the order of their numbers. If you have only a few bright objects in one scan, you can go from Tutorial 1 to Tutorial 11.

<a id="before-you-start"></a>
## Before you start

**The example data.** `specimen_01` and `specimen_02` are two scans at a quarter of their resolution: 14.17 µm for each voxel. `specimen_03` to `specimen_14` are 12 regions of one specimen, at 6.68 µm for each voxel. Each region is one scan of the project.

**What a region is not.** The 12 regions are not 12 specimens. A comparison of these regions is an example, not a finding.

**Your numbers.** If you use your own data, your numbers are different. A stroke that you paint by hand is never exactly the stroke of the video. Then the numbers of Tutorials 6 to 10 and 12 are different too.

**The marked particles.** Some tutorials compare a count of the program with particles that a software tool marked in a list of bright spots. A person did not count them. These marks are not a known truth.

NOTE: The videos show a pointer and captions. The program draws them only in the videos. A click is a click with the left button.

---

<a id="tutorial.1"></a>
## Tutorial 1: Look at a dataset

[![Video 1: Look at a dataset. A frame of the video with the title.](img/08/video-01.jpg)](video/01-look-at-a-dataset.mp4)

*Click the picture to play the video (2:35).*

**What this tutorial shows**

- Open a dataset and read its size.
- Turn, move and zoom the 3D view.
- Choose a render mode, a preset and a window.
- Cut into the volume.
- Look at slices in three planes.

**Before you start**

- You need a folder with the slices of a scan. The folder of `specimen_01` has 439 slices.

### Open the dataset

1. Click **File**, then **Open folder...**.
2. Choose the folder that holds the slices.

    The **3D view** shows a grey block in a box. The status bar says that the dataset is loaded.

3. Read the **Dataset** section.

    **Dimensions** is 712 x 712 x 439 voxels, and **Voxel size** is 14.17 µm. The voxel size is the edge of one voxel. Sizes in µm depend on it.

4. Click the header of the **Dataset** section to close it.

### Use the 3D view

5. Drag with the left button in the 3D view to turn the volume.
6. Drag with the right button to move the volume.
7. Turn the wheel to zoom.
8. Double-click the view to fit the volume again.
9. In the **Render** section, click the **Mode** list.
10. Click **Max intensity (MIP)**.

    The view shows the brightest voxel on each line of sight. The specimen looks white and transparent.

11. In the **Mode** list, click **Composite** again. This mode uses colour, opacity and light.
12. Click the header of the **Render** section to close it.
13. In the **Transfer function** section, click **Presets**.
14. Click **Hot metal**. A preset sets the colour and the opacity for each grey value.

    The specimen is yellow and orange, with a red haze around it. The haze is the container and noise.

15. Click the first **Window** value of the **Transfer function** section.
16. Type `30`.
17. Press `Enter`.

    The haze is gone. The window hides grey values. It does not change the data.

![The 3D view with the Hot metal preset, two times. Left, the window starts at 1 and a red haze surrounds the specimen. Right, the window starts at 30.](img/08/t01-window.jpg)

*The window hides the haze of the container and the noise.*

### Cut into the volume

18. Click the header of the **Transfer function** section to close it.
19. In the **Camera** section, click **Bottom** to see the volume from below.
20. Click **Iso**.
21. Open the **Clipping** section.
22. Hold `Shift` and drag the top face of the box down.

    The cut shows the inside. The bright yellow part is denser. **Z (slices)** shows a maximum of about 0.4.

![The 3D view with a cut through the specimen, next to the Clipping section.](img/08/t01-cut.jpg)

*A cut with `Shift` and a drag. The Clipping section shows its position.*

23. Click **Reset box** to remove the cut.

### Look at slices

24. Click the **Slice view** tab.

    The program shows one flat slice of the volume, in the XY plane.

25. Turn the wheel over the slice image to change the slice.
26. Drag the **Slice** slider to go further.
27. Click **XZ** to look in another direction.
28. Click **Ortho** to show the three planes together.

    Three panes and the **Crosshair** read-out show.

29. Drag in the XY pane.

    The other two panes follow the crosshair.

![The Slice view tab in Ortho: three panes with a crosshair and the Crosshair read-out.](img/08/t01-ortho.png)

*The three planes with the linked crosshair.*

NOTE: `Shift` and a drag does not cut in the view **Bottom**, because the face points to you. Click **Iso** first.

For the controls, see [Mouse controls](02-3d-view.md#viewport.orbit), [Mode](02-3d-view.md#render.mode), [Presets](03-transfer-function.md#tf.presets), [Clipping](02-3d-view.md#clip) and [Slice view](05-slice-view.md#slice).

---

<a id="tutorial.2"></a>
## Tutorial 2: Measure a structure

[![Video 2: Measure a structure. A frame of the video with the title.](img/08/video-02.jpg)](video/02-measure-a-structure.mp4)

*Click the picture to play the video (2:32).*

**What this tutorial shows**

- Measure a distance with a line.
- Outline a structure with the magic wand.
- Measure the same structure on more slices.
- Read its volume and export the table.

**Before you start**

- Do [Tutorial 1](#tutorial.1) first. Open `specimen_01` and click the **Slice view** tab.

### Measure a length and an area

1. Click the slice number.
2. Type `245`.
3. Press `Enter`.

    The slice 245 shows a large bright oval at the left.

4. Close the sections **Slice view**, **Classifier**, **Features** and **Training**.

    The **Measure** section is at the top.

5. Hold `Ctrl` and turn the wheel to zoom to the bright structure.
6. Click **Line**.
7. Drag across the structure.

    Line 1 is in the list, with a length of 2.572 mm. The list also shows the mean grey value and the position in the scan.

8. Click **Magic wand**. This tool selects the connected area with a similar grey value.
9. Click the **Tolerance** value.
10. Type `18`.
11. Press `Enter`.
12. Click the **Smoothing** value.
13. Type `5`.
14. Press `Enter`.

    **Tolerance** sets how far a grey value can differ. **Smoothing** averages the noise before the comparison.

15. Click inside the bright oval.

    An outline goes around the oval. Its area is 5.546 mm².

16. Compare the outline with the picture.
17. If the outline runs into the next structure, use a lower **Tolerance**.

![A slice with the bright oval outlined by the magic wand. The Measure section at the right lists the line and the region.](img/08/t02-wand.jpg)

*The outline of the magic wand on slice 245.*

### Measure on more slices

18. Click the field **Label new measurements as**.
19. Type `Dense`.
20. Press `Enter`.

    New measurements get this label.

21. Turn the wheel 2 notches towards you to go to slice 247.
22. Click inside the structure.
23. Do the same on the slices 249, 251 and 253.

    Four new rows have the label **Dense**.

24. Click **By label**.

    The group **Dense** shows 4 measurements, an area of 20.48 mm² and a volume of 0.5072 mm³.

![The By label list: the group Dense with four measurements, its area and its volume, and the measurements without a label.](img/08/t02-bylabel.png)

*The program adds the areas of one label.*

The volume is an estimate. The program fills the space between the slices that you measured. It covers only these slices, not the whole structure.

### Export the tables

25. Click **Export CSV...** to save each measurement.
26. Click **Export summary CSV...** to save the totals of each label.

NOTE: On this scan, the outline at **Tolerance** 18 runs into the next structure beyond slice 254. Stay between 245 and 253.

For the controls, see [Line](06-measure.md#measure.tool.line), [Magic wand](06-measure.md#measure.tool.wand), [By label](06-measure.md#measure.view.by-label) and [Export](06-measure.md#measure.export).

---

<a id="tutorial.3"></a>
## Tutorial 3: Make a movie

[![Video 3: Make a movie. A frame of the video with the title.](img/08/video-03.jpg)](video/03-make-a-movie.mp4)

*Click the picture to play the video (2:05).*

**What this tutorial shows**

- Make a full turn with one click.
- Make your own path with keyframes.
- Store a cut and the light in a keyframe.
- Export the movie as an MP4 file.

**Before you start**

- Do [Tutorial 1](#tutorial.1) first. Open `specimen_01`.
- Choose the preset **Hot metal**.
- In the **Render** section, set the **Window** to 0.12 and 0.90.
- Close all sections except **Camera**.

### Make a turntable

1. In the **Camera** section, click **Iso** for the start view.
2. In the **Flight recorder**, click **Turntable**.

    The timeline holds one full turn of 6 seconds, in 7 keyframes. **Loop** is on.

![The Flight recorder with seven keyframes on the timeline.](img/08/t03-turntable.png)

*One full turn in 7 keyframes.*

3. Click **Play**.

    The volume turns one time around.

4. Click **Stop**.
5. Click the rewind button.
6. Click **Clear** to remove the keyframes.

### Make your own path

A keyframe stores what you see. The program fills the views between the keyframes.

7. Click **Add key**.

    The timeline has 1 keyframe at 0 s.

8. Hold `Shift` and drag the top face of the box down.
9. Click **Add key**.

    The cut is now in the second keyframe.

10. Drag with the left button to turn the view.
11. Click **Add key**.
12. Hold `L` and drag in the 3D view to move the light.
13. Release the mouse button and the `L` key.
14. Click **Add key**.

    A keyframe stores the light too. The timeline has 4 keyframes.

![The 3D view with the cut and the sun marker of the light.](img/08/t03-light.jpg)

*While you hold `L`, a sun shows where the light comes from.*

15. Click the rewind button.
16. Click **Play**.

    The cut moves in, the view turns and the light moves.

NOTE: Make the cut before you turn the view. After the turn, the same drag can miss the top face.

### Export the movie

17. Click **Export movie**.

    The window **Export** opens with **Movie** selected.

18. Click **1920x1080**. A larger size takes more time.
19. Set **Movie quality**. A higher quality makes a larger file.
20. Click **Choose file and start...**.
21. Choose a folder and a name.
22. Click **Save**.

    The program makes the movie. A message says when it is ready.

![The window Export with Movie selected, the size buttons, Movie quality and the button Choose file and start.](img/08/t03-export.png)

*The window **Export**.*

For the controls, see [Turntable](04-flight-recorder-and-export.md#flight.turntable), [Add key](04-flight-recorder-and-export.md#flight.add-key) and [Export](04-flight-recorder-and-export.md#export).

---

<a id="tutorial.4"></a>
## Tutorial 4: Light in the 3D view

[![Video 4: Light in the 3D view. A frame of the video with the title.](img/08/video-04.jpg)](video/04-light.mp4)

*Click the picture to play the video (1:56).*

**What this tutorial shows**

- See what light does to a surface.
- Set the direction with one click or with a ball.
- Move the light in the picture with the `L` key.
- Fix the light to the specimen.

**Before you start**

- Do [Tutorial 1](#tutorial.1) first. Open `specimen_02`.
- Set the **Render** **Window** to 0.12 and 0.90. Use no preset, because grey shows the light best.
- Close all sections except **Render**. Turn the view until you see the specimen from below, a little at an angle.

### Set the light

1. In the **Render** section, click **Lighting**.

    The light controls and a light ball show.

2. Clear **Enabled**.

    Without light the surface looks flat.

3. Select **Enabled** again.

    Light makes edges and folds visible.

![The 3D view two times. Left, Enabled is off and the surface looks flat. Right, Enabled is on.](img/08/t04-enabled.jpg)

*The effect of the light.*

4. Click **Side**. Light from the side shows small steps on the surface.
5. Click **Top left**. This is the usual light for pictures of surfaces.
6. Drag on the light ball to choose a direction.

    The bright spot on the ball is the light. The spot and the picture change together.

7. Hold `L` and drag in the 3D view.

    A sun on a line and the word **Light** show where the light comes from.

### Fix the light to the specimen

At the start, **Light moves with** is **Camera**. The light comes from the same side of the screen.

8. Next to **Light moves with**, click **Specimen**.
9. Drag in the 3D view to turn the view.

    The light stays on the specimen. The lit side turns away.

10. Click **Camera**.
11. Select **Point light**.

    The light is near the volume. Near parts get other light than far parts. You can change the **distance**.

12. Click **Reset** to set all light values back.

![The Render section with the Lighting controls and the light ball.](img/08/t04-lighting.png)

*The Lighting controls.*

The light changes only the picture. Measurements and counts do not use it. Light works in **Composite** and **Isosurface**. It has no effect in **Max intensity (MIP)**.

For the controls, see [Lighting](02-3d-view.md#render.lighting), [Light ball](02-3d-view.md#render.light.ball), [Light moves with](02-3d-view.md#render.light.space) and [Point light](02-3d-view.md#render.light.point).

---

<a id="tutorial.5"></a>
## Tutorial 5: Make an analysis project

[![Video 5: Make an analysis project. A frame of the video with the title.](img/08/video-05.jpg)](video/05-analysis-project.mp4)

*Click the picture to play the video (3:03).*

**What this tutorial shows**

- What a project is and when you need one.
- Check if a scan can show your objects.
- Plan the number of specimens.
- Make the project.

**Before you start**

- You need the folders of your scans. Reconstruct all scans with the same settings.
- The example scans are `specimen_03`, `specimen_04` and `specimen_05`.

You want to count small particles on a specimen. For that you make an analysis project. A project holds scans, their groups, the classifiers and the results. It does not copy or change a scan.

### Start the project

1. Click **Project**, then **New project...**.

    The window **New analysis project** opens.

2. Click **Name**.
3. Type `particle_study`.
4. Click **Folder** and type the folder for the project files.
5. Click **Add scans...** and select the three scan folders.

    The list shows the three scans, with 6.68 µm for each voxel.

### Check the voxel size

The question is important: can these scans show the particles that you want to count? The window answers it in the table below **Can these scans show what you want to count?**.

6. Click the diameter field.
7. Type `20`.
8. Press `Enter`.

    Only 3 voxels lie across a particle of 20 µm. All three rows say **Too coarse**. Such a particle is a few grey squares, like noise.

9. Type `60` in the field.
10. Press `Enter`.

    9 voxels lie across the particle. The first row says **Good**.

11. Type `40` in the field.
12. Press `Enter`.

    6 voxels lie across the particle. The first row says **Count only: touching objects and sizes are not reliable**.

**Count only** is a warning. You can count such particles, but do not trust their sizes. The example keeps 40 µm, because many of its particles are smaller than 60 µm.

The rule is: diameter divided by voxel size and load step. Here it is 40 ÷ (6.68 × 1) = 6. Below 4 voxels, do not count.

Load step 2 keeps each second voxel. Then only 3 voxels are left: too coarse. Keep load step 1.

![The window New analysis project with the resolution table for a diameter of 40 µm and three pictures of one particle.](img/08/t05-resolution.png)

*The resolution table and the pictures of one particle at each load step.*

### Plan the number of specimens

13. Click **Planned specimens in each group**.
14. Type `1, 1`.

    An amber warning says that a result below 0.05 is impossible.

![The amber warning for one and one specimens.](img/08/t05-warning.png)

*One specimen in each group is too few.*

15. Type `6, 6` in place of `1, 1`.

    The warning is gone. With 6 and 6 a test can give a small p-value. Plan this before you scan.

### Make the project

16. Click **Create project**.

    The **Datasets** tab shows one row for each scan, with **6 across** in **Resolution**.

17. Look at the table and at the project tree at the left.

    The table shows the state of each scan. A click in the tree opens a scan.

In the tree, each scan has three marks. **L** means that you painted on the scan. **S** means that there is a result. **R** means that you reviewed the count.

![The Datasets tab with three scans and the project tree with its legend.](img/08/t05-datasets.png)

*The new project.*

For the controls, see [Project](09-analysis.md#project), [New project](09-analysis.md#project.new.create), [Resolution check](09-analysis.md#project.new.resolution) and [Group sizes](09-analysis.md#project.groups.sizes).

---

<a id="tutorial.6"></a>
## Tutorial 6: Train a classifier

[![Video 6: Train a classifier. A frame of the video with the title.](img/08/video-06.jpg)](video/06-train-a-classifier.mp4)

*Click the picture to play the video (4:05).*

**What this tutorial shows**

- What a class and a classifier are.
- Paint a few strokes of each class.
- Teach the difference between a particle and a hair.
- Correct mistakes and save the classifier.

**Before you start**

- Do [Tutorial 5](#tutorial.5) first. The project `particle_study` is open.
- Click `specimen_03` in the tree and click the **Slice view** tab. Go to slice 90.
- Zoom to the two white spots with `Ctrl` and the wheel. Close the sections **Slice view** and **Measure**.

The particles, the hairs and the specimen are all bright. Brightness alone does not tell them apart. So you train a classifier.

A class is one kind of thing. You paint examples of each class, and the program learns from them. The classifier then gives a class to each voxel.

### Add a class

Three classes are there: **Particle**, **Specimen** and **Background**.

1. Click **Add class...**.
2. Click **Class 4**, then click **Rename**.
3. Type `Hair`.
4. Press `Enter`.

    Four classes show. **Hair** is number 4.

### Paint the first strokes

5. Select **Paint**.
6. Set the brush radius to 2.0 voxels.
7. Click **Particle**.
8. Paint one short stroke in each of the two white spots.

    Two yellow marks show.

9. Press `2` with the pointer on the slice.
10. Paint two strokes of **Specimen** on the wall.
11. Press `3`.
12. Paint one stroke of **Background** in the air and one in the hollow part.
13. Set the radius to 1.0.
14. Press `4`.
15. Paint two strokes of **Hair** along two long hairs.

A few strokes at different places teach more than one large area. Similar voxels add nothing new.

![The slice with strokes of the four classes and the Classifier section with the number of painted voxels.](img/08/t06-strokes.png)

*A few strokes of each class, at different places.*

### Train with Live update

16. Click **Live update**.

    The button is green: **Live update: on**. The program learns and gives a class to each voxel of the slice.

17. Go to slice 60.
18. Zoom in on the spots below the wall.

    You look along the hairs here. Each hair is a small bright spot. Some spots have a yellow core.

The program calls the middle of these hairs **Particle**, and that is wrong. In one slice, a hair that is cut across looks like a small particle. The slices above and below show the difference.

19. Zoom out again.
20. Press `4`.
21. Paint **Hair** with short strokes on some of the spots.

    The yellow cores go away, also in spots that you did not paint. The large particle stays yellow. The program also looks at the voxels above and below.

![The slice before and after the Hair strokes. Before, many hairs have a yellow core. After, they are green.](img/08/t06-hairs.jpg)

*A particle against a hair: the yellow cores of the hairs go away.*

### Correct more mistakes

22. Go back to slice 90.
23. Press `2`.
24. Paint two strokes of **Specimen** on the bright wall at the right.
25. Press `4`.
26. Paint **Hair** on some short hairs.

    The wall is blue.

### See what one wrong stroke does

27. Press `1`.
28. Paint one stroke of **Particle** along a hair.

    Yellow edges show on almost all hairs and on the wall.

29. Click **Undo**.

    The picture from before is back. One wrong stroke can spoil the result, so look at the picture after each stroke.

![The slice with one wrong stroke, and the same slice after Undo.](img/08/t06-wrong.png)

*One wrong stroke changes the whole picture. **Undo** takes it back.*

### Check a new slice and save

30. Clear **Paint**.
31. Go to slice 160, where you painted no stroke.

    The hairs are green, the wall is blue and one particle is yellow.

32. Click **Live update** to stop it.

    While **Live update** is off, the program only stores your strokes.

33. Click **Save as v1**.

    The classifier is version 1 of the project. The button now says **Save as v2**.

Show the program what a particle is, and also what only looks like one.

For the controls, see [Train](09-analysis.md#train), [Add class](09-analysis.md#train.class.add), [Live update](09-analysis.md#train.live) and [Save](09-analysis.md#train.save).

---

<a id="tutorial.7"></a>
## Tutorial 7: Check a classifier

[![Video 7: Check a classifier. A frame of the video with the title.](img/08/video-07.jpg)](video/07-check-a-classifier.mp4)

*Click the picture to play the video (4:23).*

**What this tutorial shows**

- Compare the prediction with the scan.
- See where the classifier is not sure.
- Read the out-of-bag check and the honest check.
- Test the classifier on another region.

**Before you start**

- Do [Tutorial 6](#tutorial.6) first. Version 1 of the classifier is saved.
- Open `specimen_03` on the **Slice view** tab and go to slice 60. Close the sections **Slice view** and **Measure**.

CAUTION: This tutorial paints test strokes on `specimen_04`. The classifier also learns from the painted scans that are not open. Close the project and copy its folder `particle_study.rvoxproj`. Do this tutorial in the copy. Use the original project for Tutorials 8 and 9.

The classifier gives a class to each voxel. This tutorial shows four ways to see how good it is.

### First way: the wipe line

1. Click **Wipe line**.

    Left of the line is the scan. Right of the line is the prediction.

2. Drag the round handle across the picture.
3. Look at each spot: is it a hair or a particle?
4. Click **Wipe line** again to remove the line.

![A slice with the wipe line: the scan at the left and the prediction at the right.](img/08/t07-wipe.png)

*The wipe line compares the scan with the prediction.*

### Second way: uncertainty

5. Click **Uncertainty**.

    Strong yellow means that the classifier is not sure.

Outlines are always uncertain. A hair or a particle that is yellow all over needs more strokes.

![A slice with the Uncertainty overlay: yellow outlines around the hairs and the wall.](img/08/t07-uncertainty.png)

*Yellow shows where the classifier is not sure.*

6. Click **Uncertainty** again to turn it off.

### Third way: the numbers

7. Close the section **Classifier**.
8. Read the line **Out-of-bag check** in the **Training** section.

    It says 100 % right. This is too good to be true.

The out-of-bag check tests voxels next to the voxels that the classifier learned from. Neighbours are almost equal, so the test is too easy.

9. Click **Check held-out strokes**.

    This check leaves out whole strokes and then tests them. It says **Held-out strokes: 96 % right**, with a table and two warnings.

10. Read the row **Particle** of the table.

    Recall is 97 % and precision is 72 %.

Recall 97 % means: of the voxels painted as **Particle**, 97 % got this class. Precision 72 % means: of the voxels that the program calls **Particle**, only 72 % were painted as **Particle**.

11. Read the lower table.

    It shows 24 voxels of the specimen wall with the class **Particle**. This is why the precision is low.

12. Read the warnings.

    Two classes have only 2 strokes. Three or more strokes give a surer number.

![The result of Check held-out strokes: 96 % right, a table with recall and precision, and a table of answers.](img/08/t07-check.png)

*The honest check on held-out strokes.*

### Fourth way: another region

The fourth way is the best. You test the classifier on a region where it learned nothing.

13. Open the section **Classifier**.
14. Click `specimen_04` in the tree.
15. Go to slice 251.
16. Keep **Live update** off.
17. Select **Paint** and set the radius to 1.0.
18. Paint 4 strokes of **Particle**, 3 of **Specimen**, 3 of **Background** and 4 of **Hair**.

    A warning says that the classifier does not include the latest strokes. This is correct. These strokes are the right answers for the test.

19. Click `specimen_03` in the tree.
20. Close the section **Classifier**.
21. In the list next to **Score on this scan**, choose `specimen_04`.
22. Click **Score on this scan**.

    The result is **specimen_04: 95 % right**. For **Particle**, recall is 94 % and precision is 100 %.

A warning says that **Particle** has too few voxels for a sure number. A number is only as good as the strokes behind it. Paint test strokes at difficult places too.

### A warning about grey values

23. Open the section **Classifier**.
24. Click `specimen_05` in the tree.

    The region is a thin sheet. An amber line says that its grey values differ by 38 %.

![A slice of the thin sheet and the amber line about other grey values.](img/08/t07-grey.png)

*The warning about other grey values.*

The scan is the same here, but the region holds no thick wall. The warning compares the materials. So a warning is not proof: look for the reason, then look at the prediction.

25. Click the **Datasets** tab.
26. Read the column **Grey values**.

    It says **same (9 %)** for `specimen_04` and **differs (38 %)** for `specimen_05`.

Look at the picture first, then at the honest check, then at another region.

For the controls, see [Wipe line](09-analysis.md#train.overlay.wipe), [Out-of-bag check](09-analysis.md#train.oob), [Honest check](09-analysis.md#train.check) and [Grey values](09-analysis.md#train.grey).

---

<a id="tutorial.8"></a>
## Tutorial 8: The prediction in 3D

[![Video 8: The prediction in 3D. A frame of the video with the title.](img/08/video-08.jpg)](video/08-prediction-in-3d.mp4)

*Click the picture to play the video (3:23).*

**What this tutorial shows**

- See the particles before the training.
- Colour the whole scan by class.
- Show one class only.
- Export the class map and the masks.

**Before you start**

- Do [Tutorial 6](#tutorial.6) first. Version 1 of the classifier is saved.
- Open `specimen_03` on the **3D view** tab. Turn the view so that you see the hairs.
- Set the **Window** to 0.25 and 1. Close all sections except **Prediction**.

This is a region with hairs in 3D. Particles sit between the hairs, but most of them are hard to see.

### See the particles in Max intensity

1. Open the section **Render**.
2. Set **Mode** to **Max intensity (MIP)**.

    The particles are white spots. In front of the white wall you cannot see them.

![The region in Max intensity: white spots on grey hairs and a white wall.](img/08/t08-mip.jpg)

*Before the training, the particles show as white spots.*

3. Set **Mode** to **Composite** again.
4. Close the section **Render**.

### Colour the scan by class

5. Click **Show prediction in 3D**.

    Each voxel of the scan gets a class. The box at the top left says **Colours: prediction**. The hairs are green.

6. Select **Show only the checked classes**.

    All other voxels are left out.

7. Clear the check box **Specimen**.
8. Clear the check box **Hair**.

    Only the class **Particle** is left: yellow pieces on black.

![Only the class Particle in 3D: large yellow pieces and a column of very small pieces.](img/08/t08-particles.jpg)

*Only the class **Particle**.*

The large pieces are particles. The program will count them. The column of very small pieces is not particles: these are bright places in the specimen wall. In 3D you see such mistakes at once. In the count, a size limit takes them out.

### Look inside

9. Select **Specimen** and **Hair** again.
10. Open the section **Clipping**.
11. Set the maximum of **Z (slices)** to 0.6.
12. Set the minimum of **Z (slices)** to 0.3.

    A slab shows. The wall is blue, the hairs are green and one particle is yellow.

13. Close the section **Clipping**.
14. Click **Make the prediction again**.

    **Only inside the clip box** is selected, so the program works on this part only. The section says that only the box has classes. Use this to test on a very large scan.

![A slab of the region in class colours inside the orange clip box.](img/08/t08-clip.jpg)

*The clip box shows the inside, and limits the prediction.*

15. Open the section **Clipping** and click **Reset box**.
16. Close the section.
17. Click **Make the prediction again** to classify the whole scan again.

### Export the class map and the masks

18. Click **Export prediction...**.
19. Keep **Class map** selected. It is one volume, and each voxel holds its class number, from 1 to 4.
20. Keep **Masks** selected. A mask is one volume for each class: 255 in the class and 0 elsewhere.
21. Under **Format**, choose **TIFF slices** or **NRRD files**.

    TIFF slices open in most programs. NRRD is one file for each volume and keeps the voxel size. The window shows the size: about 248 MB.

![The window Export prediction with Class map, Masks and the two formats.](img/08/t08-export.png)

*The window **Export prediction**.*

22. Click **Choose folder and export...**.

    The program makes a folder with the files and an info file. The status bar says **Prediction exported** (1650 files).

When you train again, this picture is not current. The section says so, and you make the prediction again.

For the controls, see [Prediction in 3D](09-analysis.md#predict), [Show only the checked classes](09-analysis.md#predict.only), [Clip box](09-analysis.md#predict.clip) and [Export](09-analysis.md#predict.export.start).

---

<a id="tutorial.9"></a>
## Tutorial 9: Count with a classifier

[![Video 9: Count with a classifier. A frame of the video with the title.](img/08/video-09.jpg)](video/09-count-with-a-classifier.mp4)

*Click the picture to play the video (3:56).*

**What this tutorial shows**

- Count the particles of the whole region.
- What the size and shape limits do.
- Why small particles are missed.
- Check the count against a list of marked particles.

**Before you start**

- Do [Tutorial 6](#tutorial.6) first. Version 1 of the classifier is saved.
- Use the project of Tutorial 6, without the test strokes of Tutorial 7.
- Open `specimen_03` on the **3D view** tab. Open the sections **Count** and **Review**.

Look at the picture and guess how many particles there are. Then let the program count.

### Choose the class

The row **Count the class** sets which voxels are the objects. Check it before you count.

1. Click the list **Count the class**.

    The list shows the classes of the classifier: **Particle**, **Specimen**, **Background** and **Hair**.

2. Click **Particle**.

![The Count section with the list Count the class open. The list shows four classes.](img/08/t09-class.png)

*Choose the class that the program counts.*

### Count

3. Click **Count from the classifier result**.

    Each voxel gets a class. Then touching **Particle** voxels become one object. The count is **69 particles**.

4. Read **Found by the program** and **Rejected**.

    The program found 260 objects and rejected 221 of them.

The limits decide which objects count. An object counts as one particle from 28 to 50 µm. These limits come from the 40 µm of the project.

### Set the size limits

5. Click the second field of **One particle**.
6. Type `90`.
7. Press `Enter`.

    Some particles are larger than 50 µm. The count is **62 particles**.

![The Count section: 62 particles, the objects found and rejected, and the histogram of diameters with two white lines.](img/08/t09-count.png)

*The histogram of the diameters. An object between the white lines is one particle.*

8. Click **Shape limits**.

    Two histograms show: **sphericity at least** 0.60 and **elongation at most** 2.50.

Shape limits take out objects that are not round, or long and thin. A piece of a hair is long and thin.

9. Click **Shape limits** again to close it.

A clump is an object much larger than a typical particle. The program counts it as more than one particle, from its volume.

### Find what is missed

10. Click the **Slice view** tab and go to slice 57.
11. Zoom in on the small particle at the lower left.

    It is a small spot with a pale core and a green edge.

Only its core got the class **Particle**. The edge got the class **Hair**. So the object is too small, and the limit rejects it. The program saw only large particles before.

12. Select **Paint** and set the radius to 1.0.
13. Click **Particle**.
14. Paint over the whole small particle.
15. Go to slice 160 and paint one more whole small particle.
16. Click **Train now**.

    It trains one time, without **Live update**.

17. Go to slice 57.

    The whole small spot is yellow.

![The slice before and after Train now. Before, only the core of a small particle is pale. After, the whole spot is yellow.](img/08/t09-small.png)

*The classifier now knows a small particle.*

### Count again

18. Click **Save as v2**.
19. Click the **3D view** tab.
20. Click **Count from the classifier result**.

    The count is **67 particles**, made with version 2.

The number changed only a little, from 62 to 67. Is the count better? Look at the parts. Version 1 counted 39 objects, and version 2 counts 48.

Version 2 has **In 9 clumps**: 28 particles. The other 19 particles of the difference come from clumps. The program thinks that a large object is many small ones.

### Check against the marked particles

A software tool marked 42 clear particles of this region, from a list of bright spots. A second look gave 53. Some small bright spots are doubtful, and this is normal for real data.

Version 2 found 38 of the 42 clear particles. Version 1 found 30. Compare the places, not only the numbers.

21. Click **Save result**.

    The count is a draft until you save it. The mark **S** of the scan turns green.

![The 3D view with the coloured objects and the Count section with 67 particles.](img/08/t09-result.jpg)

*The count of version 2.*

The same number does not mean the same objects. Look at what was counted.

For the controls, see [Count](09-analysis.md#count), [Count the class](09-analysis.md#count.class), [Count from the classifier](09-analysis.md#count.from-classifier), [Histogram](09-analysis.md#count.histogram), [Shape limits](09-analysis.md#count.shape) and [Save result](09-analysis.md#count.save).

---

<a id="tutorial.10"></a>
## Tutorial 10: Count all scans and review

[![Video 10: Count all scans and review. A frame of the video with the title.](img/08/video-10.jpg)](video/10-review-a-count.mp4)

*Click the picture to play the video (3:42).*

**What this tutorial shows**

- Count all other scans with one click.
- Decide about the objects that the program is not sure about.
- What the review does not show.
- Export the objects.

**Before you start**

- Do [Tutorial 9](#tutorial.9) first. Version 2 of the classifier and one count are saved.
- On the **Datasets** tab, click **Add scans...** and add `specimen_06` to `specimen_14`. The project then has 12 scans.

### Run on all

1. Click **Run on all 12...**.
2. Click **Run**.

    The program counts one scan after the other and saves each result. It says **Counted 11 of 11 scans.**

3. Read the column **Count**.

    The 11 new counts are 46, 66, 142, 195, 237, 228, 0, 15, 19, 41 and 2. All use the same classifier and the same limits.

4. Read the amber lines above the table.

    Ten scans have other grey values than the training scan. These regions hold less thick material. See [Tutorial 7](#tutorial.7).

CAUTION: A warning about grey values tells you to check the count of that scan. Do not use an unchecked count.

![The Datasets tab after Run on all: the list of warnings and the count of each scan.](img/08/t10-run.png)

*The counts and the warnings.*

5. Click **Close**.

### Review the first scan

The **Review** section lists the objects that are clumps or are close to a limit. The least certain objects are first.

6. Click the **3D view** tab, with `specimen_03` open.
7. Close the section **Count**.

    **Review** shows 24 rows. The first 9 rows are clumps.

![The Review section: 24 rows, the first nine are clumps.](img/08/t10-review.png)

*The review queue.*

8. Click the first row, a clump.
9. Click the **Slice view** tab and zoom in on the object.

    It is one large white object.

![A slice with one large particle that the program calls a clump.](img/08/t10-clump.png)

*This clump is one large particle.*

10. Click the **3D view** tab.
11. Click **It is one**.

    23 rows are left.

12. Look at each other clump in the same way.
13. Click **It is one** for one particle.
14. Click **It is 2** for two particles that touch.
15. For a long object that is a real particle, click **It is one**.
16. When the program is right, press `A` to accept.
17. For a piece of a hair, press `R` to reject.
18. For a small particle that the program rejected, click **It is one**.

    At the end, **Review** says **Nothing to review.**

The video makes these 24 decisions. Your objects have other numbers.

| Decision | Objects |
|---|---|
| **It is 2** | 1 clump |
| **It is one** | 8 clumps and 4 other objects |
| `A` | 7 objects |
| `R` | 4 objects |

### Save the reviewed count

19. Open the section **Count**.

    The count is **53 particles**, after 67 before the review.

20. Click **Save result** to store the number and your decisions.

    The mark **R** of the scan turns green.

40 of the 42 clear particles that the tool marked for Tutorial 9 are now in the count.

### What the review does not show

One of the two missing particles is long. A limit rejects it, and the program is sure. So it was never in the review.

![The 3D view with the pointer at a grey object that has no colour.](img/08/t10-missed.jpg)

*A particle that the program rejected and did not put into the review.*

CAUTION: An empty review does not mean that nothing is missed. Look at the picture.

### Export the objects

21. Click **Export table...** to save one line for each object.
22. Click **Export object volume...** to give each object its own number.
23. Click the **Datasets** tab.

    Only the first scan is **reviewed**. The other 11 counts are not reviewed yet.

In your own study, review all counts before you use them. The program counts fast. A person decides about the doubtful objects.

For the controls, see [Add scans](09-analysis.md#scans.add), [Run on all](09-analysis.md#scans.run-all), [Review](09-analysis.md#count.review), [It is one](09-analysis.md#count.review.one), [Export](09-analysis.md#count.export) and [Export object volume](09-analysis.md#count.export.volume).

---

<a id="tutorial.11"></a>
## Tutorial 11: Pick and count by hand

[![Video 11: Pick and count by hand. A frame of the video with the title.](img/08/video-11.jpg)](video/11-pick-by-hand.mp4)

*Click the picture to play the video (3:03).*

**What this tutorial shows**

- Find a view that shows only the particles.
- Pick some particles with the wand.
- Let the program find the others.
- Set the size limits and correct the clumps.

**Before you start**

- Do [Tutorial 1](#tutorial.1) first. You need no project and no classifier.
- Open `specimen_05` on the **3D view** tab. Click **Front** and zoom in.
- Set the **Window** to 0.25 and 1. Close all sections except **Render** and **Pick**.

This region is a thin sheet. Particles sit on it as bright spots.

### Show only the particles

1. In the **Render** section, set **Mode** to **Max intensity (MIP)**.

    The particles are white.

2. Set **Mode** to **Isosurface**.
3. Set the lower **Window** value to `0.8`.

    Only the brightest objects stay. The sheet is gone.

Here the particles are brighter than all else. So you do not need a classifier.

![The 3D view in Isosurface with a high window: small grey objects on black.](img/08/t11-isosurface.png)

*Only the brightest objects stay.*

### Pick, then find

4. Close the section **Render**.
5. In the section **Pick**, click **Wand**.
6. Click three particles of a usual size.

    Each one turns amber. The count is **3 particles**.

7. Click **Find all like these**.

    The program looks for objects with a similar size and grey value. It says **97 particles**. Found objects are pale blue, and clumps are violet.

8. Read **Found by the program**.

    It found 110 more objects. Many are very small: tiny hairs or noise. At this voxel size nobody can tell.

![The 3D view after Find all like these: amber picks, pale blue found objects and violet clumps.](img/08/t11-found.png)

*The result of **Find all like these**.*

NOTE: Pick particles of a usual size. A very large pick becomes a clump, and it is then not in the review queue.

### Set the limits and correct the clumps

9. Close the section **Pick**.
10. In the section **Count**, set **One particle** to `28` and `90` µm.

    These are the limits of Tutorial 9. The count is **51 particles**, with 29 particles in 10 clumps.

11. Close the section **Count**.
12. In the section **Review**, click the first clump.

    The violet objects are large single particles. The program calls them clumps because of their volume.

13. Look at each clump.
14. Click **It is one** for each clump.

    After 10 clicks, no clump is left in the queue.

15. Open the section **Count**.

    The count is **32 particles**.

![The count of 32 particles and the coloured objects.](img/08/t11-count.png)

*The count after the decisions about the clumps.*

A software tool marked 36 clear particles on this sheet. 30 of them are in the 32. Of the six missing particles, five are a little below 28 µm and one is too long. The limits decide.

The queue still lists other objects that are close to a limit. Look at them too before you use a count.

### Keep the result

16. Click **Export table...** to save the table.

    Without a project, **Save result** is grey, with a reason below it. To save the count, open a scan of a project.

Picking is fast for one scan. For many scans, a classifier does the same work each time.

For the controls, see [Pick](09-analysis.md#count.pick), [Find all like these](09-analysis.md#count.pick.find), [Limits](09-analysis.md#count.limit.min), [Review](09-analysis.md#count.review) and [Mode](02-3d-view.md#render.mode).

---

<a id="tutorial.12"></a>
## Tutorial 12: Compare groups

[![Video 12: Compare groups. A frame of the video with the title.](img/08/video-12.jpg)](video/12-compare-groups.mp4)

*Click the picture to play the video (4:05).*

**What this tutorial shows**

- Put the scans into groups.
- See when there are too few scans.
- Read the dot plot, the test and the pairs.
- Export the numbers with their origin.

**Before you start**

- Do [Tutorial 9](#tutorial.9) and [Tutorial 10](#tutorial.10) first. All 12 scans have a count.

The 12 scans are 12 regions of one specimen. They are grouped by the kind of part, to show how a comparison works. A real study needs separate specimens.

Six regions are parts with hairs, and six are parts of a thin sheet. The question of the example is: do the parts with hairs hold more particles?

### Make the groups

1. Click the **Datasets** tab.
2. Click **Groups...**.
3. Type `Hairy part`.
4. Press `Enter`.
5. Type `Thin sheet`.
6. Press `Enter`.
7. Click **Close**.
8. In the column **Group**, choose **Hairy part** for `specimen_03`, `04`, `06`, `07`, `08` and `09`.
9. Choose **Thin sheet** for `specimen_05`.

    An amber box says that with these sizes no test can give a result below 0.05.

![The Datasets table with six scans in one group, one in the other, and the amber warning.](img/08/t12-warning.png)

*Six scans in one group and one scan in the other group are not enough.*

10. Choose **Thin sheet** for `specimen_10` to `specimen_14`.

    The warning goes away when the group has three scans. The groups now have 6 and 6 scans.

### Read the dot plot and the test

11. Click the **Compare** tab.

    Each dot is one scan. The line is the median, the middle value of the group. The medians are 168.5 and 17 particles.

![The Compare tab: two groups of dots with their medians, and the test at the right.](img/08/t12-compare.png)

*Look at the dots first, then at the test.*

The test is **Mann-Whitney U**, with U 34 and **p 0.00866 (exact)**. The test asks how often chance alone would give a difference this large. Here it is less than 1 time in 100.

The **Effect** is -0.89 (rank-biserial correlation). The effect says how clear the order is. Near -1, almost each sheet has fewer particles than each hairy part.

12. In the section **Compare**, click **Mean particle diameter (µm)**.

    The medians are 35.24 and 34.05 µm, and **p** is 0.662.

A large p does not show that the groups are the same. It says only that this test found no difference.

13. Click **Particles per specimen**.
14. Select **Only reviewed counts**.

    One scan is left, and no test is possible. The list shows why each other scan is left out.

15. Clear **Only reviewed counts**.

CAUTION: This is an example, not a finding. The regions are parts of one specimen and have different sizes. Eleven counts are not reviewed.

### Group the scans in a second way

16. Click the **Datasets** tab.
17. Click **Add factor...**.
18. Type the name `Shape`.
19. Type the groups `Narrow hairy, Wide hairy, Sheet`.
20. Click **Add factor**.
21. Click **Close**.
22. In the column **Shape**, choose **Narrow hairy** for `specimen_03`, `04`, `06` and `07`.
23. Choose **Wide hairy** for `specimen_08` and `09`.
24. Choose **Sheet** for `specimen_05` and `specimen_10` to `specimen_14`.
25. Click the **Compare** tab.
26. In **Group by**, choose **Shape**.

    Three groups need another test: **Kruskal-Wallis**, with H 7.82 and p 0.00519.

This p says that at least one group differs, not which one. For that, look at the table **Pairs of groups**.

27. Read the column **p (Holm)**.

    The three values are 0.143, 0.114 and 0.143.

**p (Holm)** is corrected, because three tests have more chances to be wrong by luck. The pair **Narrow hairy** and **Sheet** has p 0.0381, and 0.114 after the correction. No pair is below 0.05. The groups are too small: one of them has only 2 scans.

![The plot of three groups and the table Pairs of groups with the column p (Holm).](img/08/t12-pairs.png)

*Three groups and the corrected pairs.*

### Export the numbers

28. Read the section **Where the numbers come from**.

    It says which classifier, which limits and which scans made the numbers.

29. Click **Export table...**.

    One CSV file gets the values, the test and all these lines.

Group the scans, look at the dots first, then at the test.

For the controls, see [Groups](09-analysis.md#project.groups), [Group sizes](09-analysis.md#project.groups.sizes), [Compare](09-analysis.md#compare), [Test](09-analysis.md#compare.test), [Pairs](09-analysis.md#compare.pairs), [Only reviewed counts](09-analysis.md#compare.reviewed) and [Where the numbers come from](09-analysis.md#compare.sources).

---

<a id="tutorial.13"></a>
## Tutorial 13: Updates, sharing and speed

[![Video 13: Updates, sharing and speed. A frame of the video with the title.](img/08/video-13.jpg)](video/13-updates-sharing-speed.mp4)

*Click the picture to play the video (2:14).*

**What this tutorial shows**

- Get a new version and go back.
- Share a project with another person.
- Test the speed of your computer.

**Before you start**

- Do [Tutorial 5](#tutorial.5) first for the part about projects.

### Share a project

Two persons can use one project on a shared folder, but only one can change it at a time.

1. Open a project that another program has open.

    The window **The project is in use** opens. It says who has the project open, on which computer and since when.

![The window The project is in use with the user, the computer, the time and the button Open read-only.](img/08/t13-inuse.png)

*The window shows who has the project open.*

2. Click **Open read-only**.

    You can open scans, compare and export. Controls that change the project are grey.

![The Datasets tab of a project that is open read-only.](img/08/t13-readonly.png)

*A project that is open read-only.*

3. To change the project, ask the other person to close it.
4. Click **Project**, then **Close project**.
5. Open the project again.

After a crash, the lock ends by itself. It ends at once on the same computer, and after 1 hour on another computer.

### Updates

6. Click **Help**.

    RVox looks for a new version once a day. You can also click **Check for updates...**.

RVox shows what changed before it installs. It keeps the version that you had.

7. Click **What's new...**.

    The window lists the changes of each version. It needs no network.

![The window What's new with the changes of a version.](img/08/t13-whatsnew.png)

*The window **What's new**.*

8. Close the window.
9. Click **Help** and find **Go back to the previous version...**.

    After an update, this entry brings the old version back. It is grey when no update was made.

### Test the speed

10. Open a command window.
11. Type `rvox diagnostics --benchmark` and press `Enter`.

    The test needs less than a minute.

12. Read the line **Run over a whole scan**.

    It says how many voxels get a class in one second.

The test computer of the video, with 2 graphics cards, did 822 million voxels per second. At that speed, a scan with 1000 million voxels needs a little more than 1 second. Your computer gives other numbers.

For the controls, see [Project lock](09-analysis.md#project.lock), [Update](07-menus-and-tools.md#update), [Go back](07-menus-and-tools.md#update.go-back) and [Speed test](07-menus-and-tools.md#diagnostics).

---

<a id="see-also"></a>
## See also

- [Get started](01-get-started.md)
- [3D view](02-3d-view.md)
- [Measure](06-measure.md)
- [Analysis: count objects and compare groups](09-analysis.md)
