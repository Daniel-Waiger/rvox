# Tutorials

This chapter has 18 written tutorials, one for each video. Tutorials 1 to 6 show the viewer. Tutorials 7 to 17 are one course about the analysis, and Tutorial 18 is about updates, sharing and speed.

In this chapter:
[The 18 tutorials](#tutorial.list) -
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
[14](#tutorial.14) -
[15](#tutorial.15) -
[16](#tutorial.16) -
[17](#tutorial.17) -
[18](#tutorial.18) -
[See also](#see-also)

<a id="tutorial.list"></a>
## The 18 tutorials

| No. | Tutorial | Video | Example data | Do first |
|---|---|---|---|---|
| 1 | [Look at a dataset](#tutorial.1) | TIME | `specimen_01` | none |
| 2 | [Find your way](#tutorial.2) | TIME | `specimen_01` | 1 |
| 3 | [Measure a structure](#tutorial.3) | TIME | `specimen_01` | 1 |
| 4 | [Cut out a part of a scan](#tutorial.4) | TIME | `specimen_01` | 1 |
| 5 | [Make a movie](#tutorial.5) | TIME | `specimen_01` | 1 |
| 6 | [Light in the 3D view](#tutorial.6) | TIME | `specimen_02` | 1 |
| 7 | [Make an analysis project](#tutorial.7) | TIME | `specimen_03`, `specimen_04`, `specimen_05` | 1 |
| 8 | [Mask: threshold and count](#tutorial.8) | TIME | project `particle_study`, `specimen_05` | 7 |
| 9 | [Train a classifier](#tutorial.9) | TIME | project `particle_study`, `specimen_03` | 7 |
| 10 | [Start from proposed classes](#tutorial.10) | TIME | project `particle_study`, `specimen_03` | 9 |
| 11 | [Check a classifier](#tutorial.11) | TIME | project `particle_study`, `specimen_03` to `specimen_05` | 9 |
| 12 | [Use the neighbours](#tutorial.12) | TIME | project `particle_study`, `specimen_03` | 11 |
| 13 | [The prediction in 3D](#tutorial.13) | TIME | project `particle_study`, `specimen_03` | 9 |
| 14 | [Count with a classifier](#tutorial.14) | TIME | project `particle_study`, `specimen_03` | 9 |
| 15 | [Count all scans and review](#tutorial.15) | TIME | project `particle_study`, all 12 regions | 14 |
| 16 | [Pick and count by hand](#tutorial.16) | TIME | `specimen_05` | 1 |
| 17 | [Compare groups](#tutorial.17) | TIME | project `particle_study`, all 12 regions | 15 |
| 18 | [Updates, sharing and speed](#tutorial.18) | TIME | project `particle_study` | 7 |

Do the tutorials in the order of their numbers. If you have only a few bright objects in one scan, go from Tutorial 1 to Tutorial 16.

<a id="before-you-start"></a>
## Before you start

**The example data.** `specimen_01` and `specimen_02` are two scans at a quarter of their resolution: 14.17 µm for each voxel. `specimen_03` to `specimen_14` are 12 regions of one specimen, at 6.68 µm for each voxel.

**What a region is not.** The 12 regions are not 12 specimens. A comparison of these regions is an example, not a finding.

**Your numbers.** With your own data, your numbers are different. A stroke that you paint by hand is never exactly the stroke of the video.

**The marked particles.** A software tool marked them in a list of bright spots. A person did not count them. They are not a known truth.

NOTE: The videos show a pointer and captions. The program draws them only in the videos.

---

<a id="tutorial.1"></a>
## Tutorial 1: Look at a dataset

[![Video 1: Look at a dataset. A frame of the video with the title.](img/08/video-01.jpg)](video/01-look-at-a-dataset.mp4)

*Click the picture to play the video (TIME).*

The window has three tabs. This tutorial uses the first two, **3D view** and **Slices**, to look at one scan. You change only the picture. The data on the disk stays the same.

**What this tutorial shows**

- Open a dataset and read its size.
- Turn, move and zoom the 3D view.
- Choose a render mode, a preset and a window.
- Cut into the volume.
- Look at slices in three planes.

**Before you start**

- State: none (the program has just started).

### Open the dataset

1. Click **File**, then **Open folder...**.
2. Choose the folder that holds the slices.

    The **3D view** shows a grey block in a box. The status bar says that the dataset is loaded.

3. Read **Dimensions** and **Voxel size** in the section **Dataset**.
4. Click the coloured bar of **Dataset** to fold it.

### Use the 3D view

1. Drag with the left button to turn the volume.
2. Drag with the right button to move it.
3. Turn the wheel to zoom. Double-click to fit the volume.
4. In **Render**, choose **Mode** > **Max intensity (MIP)**. Then choose **Composite** again.
5. In **Colours**, choose the preset **Hot metal**.
6. In **Colours**, type `30` in the first **Window** field and press `Enter`.

    The haze of the container is gone. The window changes the picture only.

![The 3D view before and after the window is set](img/08/t01-window.png)

*The 3D view before and after the window is set.*

### Cut into the volume

1. Open the section **Camera** and click **Iso**.
2. Open the section **Clipping**.
3. Hold `Shift` and drag the top face of the box down.
4. Click **Reset box** to remove the cut.

![The specimen with a cut from the top](img/08/t01-cut.png)

*The specimen with a cut from the top.*

### Look at slices

1. Click the tab **Slices**.
2. Turn the wheel over the picture to change the slice.
3. Click **XZ**, then **Ortho**.
4. Drag in one pane. The other panes follow the crosshair.

![The three panes of Ortho](img/08/t01-ortho.png)

*The three panes of Ortho.*

---

<a id="tutorial.2"></a>
## Tutorial 2: Find your way

[![Video 2: Find your way. A frame of the video with the title.](img/08/video-02.jpg)](video/02-find-your-way.mp4)

*Click the picture to play the video (TIME).*

Every tool in the program follows the same four rules. This tutorial shows them, then the colour palettes, and then what to send when something goes wrong.

**What this tutorial shows**

- Find the sections and the Advanced folds.
- Know which tool has the mouse, and stop it.
- Choose a colour palette.
- Send a report when something goes wrong.

**Before you start**

- State: the specimen open on the **3D view** tab.

### Sections and folds

1. Read the two headings **Look** and **Tools** in the side panel.
2. Click a coloured bar to open or fold a section.
3. Click **Advanced** to see the other controls of a section.

### Tools and the mouse

1. Click the tab **Slices**, then **Magic wand**.

    The status bar shows the name of the tool. A round mark is beside the pointer.

2. Hold `Space` and drag to move the picture. The tool stays on.
3. Press `Esc` to stop the tool.

One tool is on at a time. A tool goes off on another tab, in another step, or for another tool.

![The status bar with the name of the active tool](img/08/t02-tool.png)

*The status bar with the name of the active tool.*

### Palettes

1. Click **View** > **Palette** > **Colour-blind safe**.
2. Click **View** > **Palette** > **Standard** to go back.

![The side panel in the colour-blind safe palette](img/08/t02-palette.png)

*The side panel in the colour-blind safe palette.*

### The run log and a report

The program writes one log file for each run. It records your steps, warnings, errors and a crash. The files stay on your computer for 7 days. After a run that did not end normally, the next start shows a small message.

1. Click **Help** > **Save a report...**.
2. Keep **Keep the full paths** off.
3. Click **Save...** and choose a place for the file.
4. Read the files before you send them. File names and class names stay.

![The window Save a report](img/08/t02-report.png)

*The window Save a report.*

---

<a id="tutorial.3"></a>
## Tutorial 3: Measure a structure

[![Video 3: Measure a structure. A frame of the video with the title.](img/08/video-03.jpg)](video/03-measure-a-structure.mp4)

*Click the picture to play the video (TIME).*

Measurements are made on flat slices, on the tab **Slices**. This tutorial measures one dense structure, first as a length and then as areas on several slices.

**What this tutorial shows**

- Measure a distance with a line.
- Outline a structure with the magic wand.
- Measure the same structure on more slices.
- Read its volume and export the table.

**Before you start**

- State: the specimen open on the **Slices** tab.

### Measure a length and an area

1. Click the tab **Slices**.
2. Click the slice number, type `245` and press `Enter`.
3. Hold `Ctrl` and turn the wheel to zoom to the bright structure.
4. Click **Line** and drag across the structure.
5. Click **Magic wand**.
6. Set **Tolerance** to 18 and **Smoothing** to 5.
7. Click inside the structure.

    An outline goes around it. The list shows the area.

![A magic-wand outline around the bright structure](img/08/t03-wand.png)

*A magic-wand outline around the bright structure.*

### Measure on more slices

1. Type `Dense` in **Label new measurements as** and press `Enter`.
2. Go 2 slices further and click in the structure again. Do this four times.
3. Click **By label**.

    The group shows the number of measurements, the total area and a volume estimate.

![The totals of one label](img/08/t03-bylabel.png)

*The totals of one label.*

### Export the tables

1. Click **Export CSV...** to save each measurement.
2. Click **Export summary CSV...** to save the totals of each label.

---

<a id="tutorial.4"></a>
## Tutorial 4: Cut out a part of a scan

[![Video 4: Cut out a part of a scan. A frame of the video with the title.](img/08/video-04.jpg)](video/04-cut-a-part.mp4)

*Click the picture to play the video (TIME).*

A large scan is slow to work with, and often you need only one part. A crop region marks that part. The program saves it as a new scan, a substack. The original scan does not change.

**What this tutorial shows**

- Mark a part with a box.
- Turn it and look at the inside only.
- Draw an outline.
- Save the part as its own scan.

**Before you start**

- State: the specimen open on the **3D view** tab.

### Mark a part

1. In the **3D view** tab, open the section **Crop region**.
2. Click **Box**.
3. Type a name in **Name** and press `Enter`.
4. Drag the squares to move the sides. Drag the round handle to move the box.
5. Drag a coloured ring to turn the box.
6. Click **Only inside** to see what the program will save. Then click **All**.

To draw an outline, click **Freeform** and drag a line around a part. The outline goes through the whole volume.

![A box region with its handles and only the inside shown](img/08/t04-box.png)

*A box region with its handles and only the inside shown.*

### Save the part

1. Select the region in the list.
2. Click **Save substack...** and read the size.
3. When the window offers a resolution, choose the full-resolution files.
4. Click **Choose folder and save...** and select a folder.
5. Click **Open the substack**.

    The program loads the part as its own scan, at its full resolution.

![The window Substack saved](img/08/t04-saved.png)

*The window Substack saved.*

---

<a id="tutorial.5"></a>
## Tutorial 5: Make a movie

[![Video 5: Make a movie. A frame of the video with the title.](img/08/video-05.jpg)](video/05-make-a-movie.mp4)

*Click the picture to play the video (TIME).*

The section **Movie** stores views as keyframes. The program moves smoothly between them and writes a movie file.

**What this tutorial shows**

- Make a full turn with one click.
- Make your own path with keyframes.
- Store a cut and the light in a keyframe.
- Export the movie as an MP4 file.

**Before you start**

- State: the specimen with preset and window.

### Make a turntable

1. In the **3D view** tab, open the section **Camera** and click **Iso**.
2. Open the section **Movie** and click **Turntable**.
3. Click **Play**.

### Make your own path

1. Click **Stop**. Open **Advanced** and click **Clear**.
2. Click **Add key**.
3. Hold `Shift`, drag the top face of the box down and click **Add key**.
4. Turn the view and click **Add key**.
5. Hold `L`, drag to move the light and click **Add key**.
6. Click **|<**, then **Play**.

![The timeline with four keyframes](img/08/t05-timeline.png)

*The timeline with four keyframes.*

### Export the movie

1. Click **Export movie**.
2. Choose the size and the quality.
3. Click **Choose file and start...** and choose a name.

![The window Export with Movie selected](img/08/t05-export.png)

*The window Export with Movie selected.*

---

<a id="tutorial.6"></a>
## Tutorial 6: Light in the 3D view

[![Video 6: Light in the 3D view. A frame of the video with the title.](img/08/video-06.jpg)](video/06-light.mp4)

*Click the picture to play the video (TIME).*

Light shades the surfaces in the 3D view, so that you see their shape. It changes the picture only.

**What this tutorial shows**

- See what light does to a surface.
- Set the direction with one click or with a ball.
- Move the light in the picture with the L key.
- Fix the light to the specimen.

**Before you start**

- State: the second specimen open on the **3D view** tab.

### Set the light

1. In the section **Render**, clear **Light**, then select it again.
2. Click **Advanced**, then **Lighting**.
3. Click **Side**, then **Top left**.
4. Drag on the light ball to choose another direction.
5. Or hold `L` and drag in the picture.

![The light controls and the light ball](img/08/t06-light.png)

*The light controls and the light ball.*

### Fix the light to the specimen

1. In **Light moves with**, click **Specimen**.
2. Turn the view. The lit side of the specimen turns away.
3. Select **Point light** to put the light near the volume.
4. Click **Reset** to set all light values back.

NOTE: Light works in **Composite** and **Isosurface** mode. It changes no measurement and no count.

---

<a id="tutorial.7"></a>
## Tutorial 7: Make an analysis project

[![Video 7: Make an analysis project. A frame of the video with the title.](img/08/video-07.jpg)](video/07-analysis-project.mp4)

*Click the picture to play the video (TIME).*

The tab **Analysis** counts objects and compares groups. It works in six numbered steps. Before the first step you make a project, and you check that your scans can show your objects.

**What this tutorial shows**

- What a project is and when you need one.
- The six steps of the Analysis tab.
- Check if a scan can show your objects.
- Plan the number of specimens.

**Before you start**

- State: no project; the three scans are in `RVOX_ANALYSIS_ADD_SCAN`.

### Start the project

1. Click the tab **Analysis**. The start page shows.
2. Click **New project...**.
3. Type a name in **Name** and a folder in **Folder**.
4. Click **Add scans...** and select the scan folders.

### Check the voxel size

1. Type the diameter of your smallest object in **Smallest object to find, diameter**.
2. Read the resolution table. **Good** needs 8 voxels across. Below 4 voxels, do not count.

![The resolution table of the new-project window](img/08/t07-resolution.png)

*The resolution table of the new-project window.*

### Plan the number of specimens

1. Type the planned number of each group in **Planned specimens in each group**, for example `6, 6`.
2. Read the warning. Small groups cannot give a small p-value.

![The warning about small groups](img/08/t07-warning.png)

*The warning about small groups.*

### Make the project

1. Click **Create project**.

    The table **All scans** shows one row for each scan. The project line above the steps opens a scan.

The six steps are in the order of the work: **Mask**, **Train**, **Check**, **Count**, **Review**, **Compare**.

![The table All scans and the six steps](img/08/t07-steps.png)

*The table All scans and the six steps.*

---

<a id="tutorial.8"></a>
## Tutorial 8: Mask: threshold and count

[![Video 8: Mask: threshold and count. A frame of the video with the title.](img/08/video-08.jpg)](video/08-mask-and-count.mp4)

*Click the picture to play the video (TIME).*

Step 1 is optional, but look at it first. A mask keeps the voxels of some grey values. All later steps then skip the other voxels. When the grey value alone finds your objects, you can count them here, with no classifier.

**What this tutorial shows**

- Why the mask comes first.
- Set a threshold with the histogram and the methods.
- Use it as a mask.
- Count objects without a classifier.

**Before you start**

- State: a copy of the project after Tutorial 7.

### Why a mask

A mask keeps the voxels of some grey values. Training, prediction and the count then skip all other voxels. The step is optional.

### Set a threshold

1. Open the step **1 Mask**. The program starts with the method **Otsu**.
2. Choose another **Method**, for example **2 levels**, or drag the white line in the histogram.
3. Choose what to **Keep**, and read the percentage that is kept.
4. Under **Advanced**, set **Remove specks under** to remove single voxels.

![The histogram and the kept voxels on a slice](img/08/t08-threshold.png)

*The histogram and the kept voxels on a slice.*

### Use the mask

1. Click **Use as mask**.
2. Select **Show in 3D** to look at the kept voxels. Then clear the check box.
3. Click **Clear mask** to remove the mask.

![The line of the closed step Mask and the switch Only inside the mask](img/08/t08-mask.png)

*The line of the closed step Mask and the switch Only inside the mask.*

### Count without a classifier

1. Click **Count these objects**. The step **4 Count** opens.
2. Set the two size limits, for example 28 and 90 µm.
3. Review the objects, as in [Tutorial 15](#tutorial.15).

This works only when the grey value separates your objects from everything else.

![The count of the objects of a mask](img/08/t08-count.png)

*The count of the objects of a mask.*

---

<a id="tutorial.9"></a>
## Tutorial 9: Train a classifier

[![Video 9: Train a classifier. A frame of the video with the title.](img/08/video-09.jpg)](video/09-train-a-classifier.mp4)

*Click the picture to play the video (TIME).*

Grey value alone does not tell a particle from a hair: both are bright. A classifier can. A **class** is one kind of thing. You paint a few examples of each class, and the program learns what they look like.

**What this tutorial shows**

- What a class and a classifier are.
- Paint a few strokes of each class.
- Teach the difference between a particle and a hair.
- Correct mistakes and save the classifier.

**Before you start**

- State: the project after Tutorial 7.

### Add a class

1. Open the scan, then the step **2 Train**.
2. Click **Add class...**, click **Class 4**, click **Rename** and type `Hair`.

A class is one kind of thing. Here the classes are Particle, Specimen, Background and Hair.

### Paint the first strokes

1. Click **Paint** and make the brush small with `Shift` and the wheel.
2. Click **Particle** and paint in two particles.
3. Press `2` with the pointer on the slice, and paint the specimen wall.
4. Press `3` and paint the air and the hollow part.
5. Press `4` and paint along two hairs.

![The first strokes of four classes](img/08/t09-strokes.png)

*The first strokes of four classes.*

### Train and correct

1. Click **Live update**. Each voxel of the slice gets a class.
2. Go to another slice and look for mistakes.
3. Where a hair has a particle in its middle, paint Hair there.
4. Where the wall has the class Particle, paint Specimen there.
5. Click **Undo** when a stroke makes the picture worse.

![The slice before and after the Hair strokes](img/08/t09-hairs.png)

*The slice before and after the Hair strokes.*

### Save the classifier

1. Check a slice without strokes.
2. Click **Live update** to stop.
3. Click **Save as new version**.

---

<a id="tutorial.10"></a>
## Tutorial 10: Start from proposed classes

[![Video 10: Start from proposed classes. A frame of the video with the title.](img/08/video-10.jpg)](video/10-propose-classes.mp4)

*Click the picture to play the video (TIME).*

Painting from nothing is slow. **Propose classes** groups voxels that look alike, with no painting, and offers the groups as classes. You decide which groups mean something.

**What this tutorial shows**

- Let the program group the voxels.
- Look at the groups on the slice.
- Keep, rename or drop a group.
- Train from the kept groups.

**Before you start**

- State: a copy of the project after Tutorial 7.

NOTE (draft): this feature is being built. Check all control names before this text is used.

### Let the program propose classes

1. Open the scan, then the step **2 Train**.
2. Click **Propose classes**. The program groups voxels that look alike.
3. Look at the colours on several slices.

![The proposed groups on a slice](img/08/t10-groups.png)

*The proposed groups on a slice.*

### Keep what means something

1. Rename each group that shows one thing.
2. Remove a group that mixes two things.
3. Take the groups as classes, and click **Train now**.
4. Add a class and paint it where an object has no group of its own.

![The classes after the groups are taken](img/08/t10-classes.png)

*The classes after the groups are taken.*

---

<a id="tutorial.11"></a>
## Tutorial 11: Check a classifier

[![Video 11: Check a classifier. A frame of the video with the title.](img/08/video-11.jpg)](video/11-check-a-classifier.mp4)

*Click the picture to play the video (TIME).*

A classifier always gives an answer, also a wrong one. This tutorial shows four ways to judge it. The honest check is the important one: it tests the classifier on voxels that it did not learn from.

**What this tutorial shows**

- Compare the prediction with the scan.
- See where the classifier is not sure.
- Why one number reads too high, and what the honest check does.
- Test the classifier on another region.

**Before you start**

- State: a copy of the project after Tutorial 9.

### First way: the wipe line

1. In **2 Train**, open **Advanced** and click **Wipe line**.
2. Drag the round handle. Compare the colours with the scan at each spot.

![The wipe line: scan at the left, prediction at the right](img/08/t11-wipe.png)

*The wipe line: scan at the left, prediction at the right.*

### Second way: uncertainty

1. Click **Uncertainty**. Strong colour shows where the classifier is not sure.

![The uncertainty colour on a slice](img/08/t11-uncertainty.png)

*The uncertainty colour on a slice.*

### Third way: the honest check

The **Out-of-bag check** tests voxels next to the ones that the program learned from. It reads too high.

1. Open the step **3 Check** and click **Check held-out strokes**.
2. Read the share of right answers, then **Recall** and **Precision** of each class.
3. Read the table of answers and the warnings.

![The result of the held-out strokes](img/08/t11-check.png)

*The result of the held-out strokes.*

### Fourth way: another region

1. Open a second scan and paint a few strokes of each class there.
2. Keep **Live update** off.
3. Open the first scan, choose the second scan and click **Score on this scan**.

A warning about grey values is not proof of a fault. Find the reason, then look at the prediction.

![A warning about other grey values](img/08/t11-grey.png)

*A warning about other grey values.*

---

<a id="tutorial.12"></a>
## Tutorial 12: Use the neighbours

[![Video 12: Use the neighbours. A frame of the video with the title.](img/08/video-12.jpg)](video/12-use-the-neighbours.mp4)

*Click the picture to play the video (TIME).*

A classifier looks at one voxel at a time. Two switches let it use the voxels around. **Smooth the result** takes out single wrong voxels. **Second pass** learns again, and sees the first answers around each voxel.

**What this tutorial shows**

- Remove speckle with Smooth the result.
- Learn from the surroundings with Second pass.
- Compare the honest check of each choice.
- Know what each one costs.

**Before you start**

- State: a copy of the project after Tutorial 9.

### Look first

1. Look for single wrong voxels and thin specks on a few slices.
2. Run **Check held-out strokes** and note the result.

### Smooth the result

1. In **2 Train**, open the list **Use the neighbours**.
2. Click **Smooth the result**. You do not train again.
3. To reach further, set **Smoothing radius (voxels)** under **Advanced**.

Smoothing removes speckle. It can also remove objects of only a few voxels.

![A slice with and without smoothing](img/08/t12-smooth.png)

*A slice with and without smoothing.*

### Second pass

1. In the list, click **Second pass**.
2. Click **Train now**.
3. Read the line **Second pass**, and run the check again.

A second pass helps when two things look alike and only their surroundings differ. It takes about 2 times as long.

![The line Second pass with its score](img/08/t12-second.png)

*The line Second pass with its score.*

---

<a id="tutorial.13"></a>
## Tutorial 13: The prediction in 3D

[![Video 13: The prediction in 3D. A frame of the video with the title.](img/08/video-13.jpg)](video/13-prediction-in-3d.mp4)

*Click the picture to play the video (TIME).*

The slices show the classes one slice at a time. **Show in 3D** gives every voxel of the scan a class. In 3D you see mistakes that are hard to find slice by slice.

**What this tutorial shows**

- Colour the whole scan by class.
- Show one class only.
- Work on a part of a large scan.
- Export the class map and the masks.

**Before you start**

- State: a copy of the project after Tutorial 9.

### See the particles in Max intensity

1. On the tab **3D view**, set **Mode** to **Max intensity (MIP)**.
2. Set it back to **Composite**.

![The particles as white spots](img/08/t13-mip.png)

*The particles as white spots.*

### Colour the scan by class

1. Click the tab **Analysis**, open **2 Train** and click **Show in 3D**.
2. Wait until the picture shows **Colours: prediction**.
3. Select **Show only the checked classes**.
4. Clear the check boxes **Specimen** and **Hair**.

![Only the class Particle in 3D](img/08/t13-particles.png)

*Only the class Particle in 3D.*

### Look inside, or work on a part

1. On the tab **3D view**, open **Clipping** and set the Z range.
2. Return to **Analysis** and click **Make the prediction again**.

    Only the voxels in the clip box get a class.

3. Reset the clip box, and make the prediction again.

![A slab of the classes](img/08/t13-clip.png)

*A slab of the classes.*

### Export the class map and the masks

1. Click **Export prediction...**.
2. Select **Class map** and **Masks**, and choose the format.
3. Click **Choose folder and export...**.

![The window Export prediction](img/08/t13-export.png)

*The window Export prediction.*

---

<a id="tutorial.14"></a>
## Tutorial 14: Count with a classifier

[![Video 14: Count with a classifier. A frame of the video with the title.](img/08/video-14.jpg)](video/14-count-with-a-classifier.mp4)

*Click the picture to play the video (TIME).*

Step 4, **Count**, makes objects from the voxels of one class. A count is not an answer yet. The limits decide which objects count, and you must look at what was missed.

**What this tutorial shows**

- Count the particles of the whole region.
- What the size and shape limits do.
- Why small particles are missed.
- Check against a list of marked particles.

**Before you start**

- State: the project after Tutorial 9.

### Choose the class and count

1. Open the step **4 Count**.
2. In **Count the class**, choose **Particle**.
3. Click **Count from the classifier result**.
4. Read the number and the lines below it.

![The count with the lines below it](img/08/t14-count.png)

*The count with the lines below it.*

### Set the limits

1. Type `90` in the second field of **One particle**.
2. Open **Advanced**, then **Shape limits**, to see the two shape limits.

### Find what is missed

1. Open **2 Train** and go to a slice with a small particle.
2. Paint two whole small particles as Particle.
3. Click **Train now**, then **Save as v2**.
4. Open **4 Count** and count again.

![A small particle before and after the training](img/08/t14-small.png)

*A small particle before and after the training.*

### Check and save

1. Compare the places of the objects with a list that you made by eye.
2. Click **Save result**.

![The counted objects in 3D](img/08/t14-result.png)

*The counted objects in 3D.*

---

<a id="tutorial.15"></a>
## Tutorial 15: Count all scans and review

[![Video 15: Count all scans and review. A frame of the video with the title.](img/08/video-15.jpg)](video/15-review-a-count.mp4)

*Click the picture to play the video (TIME).*

**Run on all** counts every scan with the same classifier and the same limits. Then comes step 5, **Review**: the program lists the objects that it is not sure about, and a person decides.

**What this tutorial shows**

- Count all other scans with one click.
- Decide about the objects that the program is not sure about.
- What the review does not show.
- Export the objects.

**Before you start**

- State: the project after Tutorial 14, with `specimen_06` to `specimen_14` in `RVOX_ANALYSIS_ADD_SCAN`.

### Run on all

1. In **All scans**, click **Run on all...**.
2. Click **Run**. The program counts each scan and saves its result.
3. Read the warnings about grey values.

![The table after the run](img/08/t15-run.png)

*The table after the run.*

### Review the first scan

1. Click the scan, then open the step **5 Review**.
2. Click a row of the queue. The views move to the object.
3. Click **It is one**, or type a number and click **It is N**.
4. Press `A` to accept, or `R` to reject.

![The queue of the step Review](img/08/t15-review.png)

*The queue of the step Review.*

![A large particle that the program called a clump](img/08/t15-clump.png)

*A large particle that the program called a clump.*

### Save the reviewed count

1. Open the step **4 Count** and click **Save result**.

### What the review does not show

The queue lists only objects that the program is not sure about. An object that a limit rejects with certainty is not in it.

![A particle that is not in the count](img/08/t15-missed.png)

*A particle that is not in the count.*

### Export the objects

1. Click **Export table...** for one line for each object.
2. Under **Advanced**, click **Export object volume...**.

---

<a id="tutorial.16"></a>
## Tutorial 16: Pick and count by hand

[![Video 16: Pick and count by hand. A frame of the video with the title.](img/08/video-16.jpg)](video/16-pick-by-hand.mp4)

*Click the picture to play the video (TIME).*

For bright objects in one scan you need no training and no project. You find a view that shows only the objects, pick a few, and let the program find the others.

**What this tutorial shows**

- Find a view that shows only the particles.
- Try the analysis without a project.
- Pick some particles, let the program find the others.
- Set the size limits and correct the clumps.

**Before you start**

- State: no project; the scan open on the **3D view** tab.

### Show only the particles

1. On the tab **3D view**, set **Mode** to **Isosurface**.
2. Type `204` in the first **Window** field of **Colours**.

![Only the bright objects stay](img/08/t16-isosurface.png)

*Only the bright objects stay.*

### Pick, then find

1. Open **Analysis** and click **Try on this scan, no project**.
2. Open the step **4 Count**, then **By hand**.
3. Click **Wand** and click three particles of a usual size.
4. Click **Find all like these**.

![The picked and found objects](img/08/t16-found.png)

*The picked and found objects.*

### Set the limits and correct the clumps

1. Set the limits to 28 and 90 µm.
2. Open the step **5 Review**.
3. Click a clump, look at it and click **It is one**.

![The count after the review](img/08/t16-count.png)

*The count after the review.*

### Keep the result

Without a project you can click **Export table...**. To save a count, open a scan of a project.

---

<a id="tutorial.17"></a>
## Tutorial 17: Compare groups

[![Video 17: Compare groups. A frame of the video with the title.](img/08/video-17.jpg)](video/17-compare-groups.mp4)

*Click the picture to play the video (TIME).*

Step 6, **Compare**, shows one dot for each scan and asks a question: do the groups differ? The test answers how often chance alone would give such a difference. It cannot say that two groups are the same.

**What this tutorial shows**

- Put the scans into groups.
- See when there are too few scans.
- Read the dot plot, the test and the pairs.
- Export the numbers with their origin.

**Before you start**

- State: the project after Tutorial 15.

### Make the groups

1. Open the project line and click **Groups...**.
2. Type a name for each group and press `Enter`.
3. In **All scans**, choose the group of each scan.

![The warning about a group with one scan](img/08/t17-warning.png)

*The warning about a group with one scan.*

### Read the dot plot and the test

1. Open the step **6 Compare**.
2. Look at the dots first. The line is the median of the group.
3. Read the test, the p-value and the effect.
4. Read the notes of the test.

A large p-value does not show that the groups are the same.

![The dot plot with the test](img/08/t17-compare.png)

*The dot plot with the test.*

### Group the scans in a second way

1. In **All scans**, click **Add factor...**.
2. Type the factor name and its groups, then choose a group for each scan.
3. In **Compare**, choose the factor in **Group by**.
4. Read the pairs in the column **p (Holm)**.

![The table of pairs](img/08/t17-pairs.png)

*The table of pairs.*

### Export the numbers

1. Open **Advanced** to read where the numbers come from.
2. Click **Export table...**.

---

<a id="tutorial.18"></a>
## Tutorial 18: Updates, sharing and speed

[![Video 18: Updates, sharing and speed. A frame of the video with the title.](img/08/video-18.jpg)](video/18-updates-sharing-speed.mp4)

*Click the picture to play the video (TIME).*

This tutorial is for a group that shares projects, and for the person who installs the program.

**What this tutorial shows**

- Get a new version and go back.
- Share a project with another person.
- Test the speed of your computer.

**Before you start**

- State: the project after Tutorial 17, held open by a second program.

### Share a project

1. Open a project that another program has open. The dialog **The project is in use** shows.
2. Click **Open read-only** to look at it.
3. Ask the other person to close the project before you change it.

![The dialog that names the holder](img/08/t18-inuse.png)

*The dialog that names the holder.*

![The table of a read-only project](img/08/t18-readonly.png)

*The table of a read-only project.*

### Updates

1. Click **Help** > **Check for updates...**.
2. Click **Help** > **What's new...** to read the changes.
3. Click **Help** > **Go back to the previous version...** to bring the old one back.

![The window What's new](img/08/t18-whatsnew.png)

*The window What's new.*

### Test the speed

1. Open a command window.
2. Type `rvox diagnostics --benchmark` and press `Enter`.
3. Read the line **Run over a whole scan**.

---

<a id="see-also"></a>
## See also

- [Get started](01-get-started.md)
- [3D view](02-3d-view.md)
- [Slices](05-slice-view.md)
- [Measure](06-measure.md)
- [Analysis](09-analysis.md)

## Pictures to make from the new videos

Delete this section when the chapter goes live. `TIME` in the text above is the length of each new video.

| Picture | From video | What it shows |
|---|---|---|
| `img/08/video-01.jpg` | 1 | A frame with the title card |
| `img/08/video-02.jpg` | 2 | A frame with the title card |
| `img/08/video-03.jpg` | 3 | A frame with the title card |
| `img/08/video-04.jpg` | 4 | A frame with the title card |
| `img/08/video-05.jpg` | 5 | A frame with the title card |
| `img/08/video-06.jpg` | 6 | A frame with the title card |
| `img/08/video-07.jpg` | 7 | A frame with the title card |
| `img/08/video-08.jpg` | 8 | A frame with the title card |
| `img/08/video-09.jpg` | 9 | A frame with the title card |
| `img/08/video-10.jpg` | 10 | A frame with the title card |
| `img/08/video-11.jpg` | 11 | A frame with the title card |
| `img/08/video-12.jpg` | 12 | A frame with the title card |
| `img/08/video-13.jpg` | 13 | A frame with the title card |
| `img/08/video-14.jpg` | 14 | A frame with the title card |
| `img/08/video-15.jpg` | 15 | A frame with the title card |
| `img/08/video-16.jpg` | 16 | A frame with the title card |
| `img/08/video-17.jpg` | 17 | A frame with the title card |
| `img/08/video-18.jpg` | 18 | A frame with the title card |
| `img/08/t01-window.png` | 1 | The 3D view before and after the window is set |
| `img/08/t01-cut.png` | 1 | The specimen with a cut from the top |
| `img/08/t01-ortho.png` | 1 | The three panes of Ortho |
| `img/08/t02-tool.png` | 2 | The status bar with the name of the active tool |
| `img/08/t02-palette.png` | 2 | The side panel in the colour-blind safe palette |
| `img/08/t02-report.png` | 2 | The window Save a report |
| `img/08/t03-wand.png` | 3 | A magic-wand outline around the bright structure |
| `img/08/t03-bylabel.png` | 3 | The totals of one label |
| `img/08/t04-box.png` | 4 | A box region with its handles and only the inside shown |
| `img/08/t04-saved.png` | 4 | The window Substack saved |
| `img/08/t05-timeline.png` | 5 | The timeline with four keyframes |
| `img/08/t05-export.png` | 5 | The window Export with Movie selected |
| `img/08/t06-light.png` | 6 | The light controls and the light ball |
| `img/08/t07-resolution.png` | 7 | The resolution table of the new-project window |
| `img/08/t07-warning.png` | 7 | The warning about small groups |
| `img/08/t07-steps.png` | 7 | The table All scans and the six steps |
| `img/08/t08-threshold.png` | 8 | The histogram and the kept voxels on a slice |
| `img/08/t08-mask.png` | 8 | The line of the closed step Mask and the switch Only inside the mask |
| `img/08/t08-count.png` | 8 | The count of the objects of a mask |
| `img/08/t09-strokes.png` | 9 | The first strokes of four classes |
| `img/08/t09-hairs.png` | 9 | The slice before and after the Hair strokes |
| `img/08/t10-groups.png` | 10 | The proposed groups on a slice |
| `img/08/t10-classes.png` | 10 | The classes after the groups are taken |
| `img/08/t11-wipe.png` | 11 | The wipe line: scan at the left, prediction at the right |
| `img/08/t11-uncertainty.png` | 11 | The uncertainty colour on a slice |
| `img/08/t11-check.png` | 11 | The result of the held-out strokes |
| `img/08/t11-grey.png` | 11 | A warning about other grey values |
| `img/08/t12-smooth.png` | 12 | A slice with and without smoothing |
| `img/08/t12-second.png` | 12 | The line Second pass with its score |
| `img/08/t13-mip.png` | 13 | The particles as white spots |
| `img/08/t13-particles.png` | 13 | Only the class Particle in 3D |
| `img/08/t13-clip.png` | 13 | A slab of the classes |
| `img/08/t13-export.png` | 13 | The window Export prediction |
| `img/08/t14-count.png` | 14 | The count with the lines below it |
| `img/08/t14-small.png` | 14 | A small particle before and after the training |
| `img/08/t14-result.png` | 14 | The counted objects in 3D |
| `img/08/t15-run.png` | 15 | The table after the run |
| `img/08/t15-review.png` | 15 | The queue of the step Review |
| `img/08/t15-clump.png` | 15 | A large particle that the program called a clump |
| `img/08/t15-missed.png` | 15 | A particle that is not in the count |
| `img/08/t16-isosurface.png` | 16 | Only the bright objects stay |
| `img/08/t16-found.png` | 16 | The picked and found objects |
| `img/08/t16-count.png` | 16 | The count after the review |
| `img/08/t17-warning.png` | 17 | The warning about a group with one scan |
| `img/08/t17-compare.png` | 17 | The dot plot with the test |
| `img/08/t17-pairs.png` | 17 | The table of pairs |
| `img/08/t18-inuse.png` | 18 | The dialog that names the holder |
| `img/08/t18-readonly.png` | 18 | The table of a read-only project |
| `img/08/t18-whatsnew.png` | 18 | The window What's new |
