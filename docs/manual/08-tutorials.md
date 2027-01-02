# Tutorials

This chapter has 18 written tutorials, one for each video. Tutorials 1 to 6 show the viewer. Tutorials 7 to 17 are one course about the analysis, and Tutorial 18 is about updates, sharing and speed.

The videos show RVox 0.4.0.

The videos have captions. Click **Voice on** to hear the captions read by a computer voice.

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
| 1 | [Look at a dataset](#tutorial.1) | 4:01 | `specimen_01` | none |
| 2 | [Find your way](#tutorial.2) | 2:10 | `specimen_01` | 1 |
| 3 | [Measure a structure](#tutorial.3) | 2:42 | `specimen_01` | 1 |
| 4 | [Cut out a part of a scan](#tutorial.4) | 2:13 | `specimen_01` | 1 |
| 5 | [Make a movie](#tutorial.5) | 2:23 | `specimen_02` | 1 |
| 6 | [Light in the 3D view](#tutorial.6) | 2:26 | `specimen_02` | 1 |
| 7 | [Make an analysis project](#tutorial.7) | 3:14 | `specimen_03`, `specimen_04`, `specimen_05` | 1 |
| 8 | [Mask: threshold and count](#tutorial.8) | 3:05 | project `particle_study`, `specimen_05` | 7 |
| 9 | [Train a classifier](#tutorial.9) | 4:48 | project `particle_study`, `specimen_03` | 7 |
| 10 | [Start from proposed classes](#tutorial.10) | 3:29 | project `particle_study`, `specimen_03` | 9 |
| 11 | [Check a classifier](#tutorial.11) | 4:37 | project `particle_study`, `specimen_03` to `specimen_05` | 9 |
| 12 | [Use the neighbours](#tutorial.12) | 4:11 | project `particle_study`, `specimen_03` | 11 |
| 13 | [The prediction in 3D](#tutorial.13) | 3:34 | project `particle_study`, `specimen_03` | 9 |
| 14 | [Count with a classifier](#tutorial.14) | 4:33 | project `particle_study`, `specimen_03` | 9 |
| 15 | [Count all scans and review](#tutorial.15) | 4:11 | project `particle_study`, all 12 regions | 14 |
| 16 | [Pick and count by hand](#tutorial.16) | 3:07 | `specimen_05` | 1 |
| 17 | [Compare groups](#tutorial.17) | 4:16 | project `particle_study`, all 12 regions | 15 |
| 18 | [Updates, sharing and speed](#tutorial.18) | 2:18 | project `particle_study` | 7 |

Do the tutorials in the order of their numbers. If you have only a few bright objects in one scan, go from Tutorial 1 to Tutorial 16.

<a id="before-you-start"></a>
## Before you start

**The example data.** `specimen_01` and `specimen_02` are two scans at a quarter of their resolution: 14.17 µm for each voxel. `specimen_03` to `specimen_14` are 12 regions of one specimen, at 6.68 µm for each voxel.

**What a region is not.** The 12 regions are not 12 specimens. A comparison of these regions is an example, not a finding.

**Your numbers.** With your own data, your numbers are different. A stroke that you paint by hand is never exactly the stroke of the video. The numbers of the videos are in the text only where they help.

**The marked particles.** A software tool marked them in a list of bright spots. A person did not count them. They are not a known truth.

NOTE: The videos show a pointer and captions. The program draws them only in the videos.

---

<a id="tutorial.1"></a>
## Tutorial 1: Look at a dataset

[![Video 1: Look at a dataset. A frame of the video with the title.](img/08/video-01.jpg)](video/01-look-at-a-dataset.mp4)

*Click the picture to play the video (4:01).*

At the first start, RVox offers settings for your computer. Then this tutorial uses the first two tabs, **3D view** and **Slices**, to look at one scan. You change only the picture. The data on the disk stays the same.

**What this tutorial shows**

- Take the settings for your computer.
- Open a dataset and read its size.
- Turn, move and zoom the 3D view.
- Choose a render mode, a preset and a window.
- Cut into the volume.
- Look at slices in three planes.

**Before you start**

- State: none (the first start of the program). When the program ran on this computer before, begin with "Open the dataset".

### Take the settings for your computer

1. Wait a few seconds. The window **Set up RVox for this computer** shows what RVox found.
2. Read the offered values and the reasons.
3. Click **Use these settings**. Or click **Keep my settings** to change nothing.

To see the offer again, click **Tools** > **System check...**. See [System check](07-menus-and-tools.md#system).

### Open the dataset

1. Click **File**, then **Open folder...**.
2. Choose the folder that holds the slices.

    The **3D view** shows a grey block in a box. The status bar says that the dataset is loaded.

3. Read **Dimensions** and **Voxel size** in the section **Dataset**.
4. Click **Load options...** to see how much detail the program loads. The table shows what each step needs.
5. Type `50` in **Threads** and press `Enter`.

    A number that is too high for your computer shows a warning sign and the reason. On a computer with 50 threads or more, no warning shows.

6. Click **Use the recommended values**. Then close the window.
7. Click the coloured bar of **Dataset** to fold it.

See [Load options](01-get-started.md#load).

### Use the 3D view

1. Drag with the left button to turn the volume.
2. Drag with the right button to move it.
3. Turn the wheel to zoom. Double-click to fit the volume.
4. In **Render**, choose **Mode** > **Max intensity (MIP)**. Then choose **Composite** again.
5. In **Colours**, choose the preset **Hot metal**.
6. In **Colours**, type `30` in the first **Window** field and press `Enter`.

    The haze of the container is gone. The window changes the picture only.

![The 3D view before and after the window is set](img/08/t01-window.jpg)

*The 3D view before and after the window is set.*

### Cut into the volume

1. Open the section **Camera** and click **Bottom**, then **Iso**.
2. Open the section **Clipping**.
3. Hold `Shift` and drag the top face of the box down.
4. Click **Reset box** to remove the cut.

![The specimen with a cut from the top](img/08/t01-cut.jpg)

*The specimen with a cut from the top.*

### Look at slices

1. Click the tab **Slices**.
2. Turn the wheel over the picture to change the slice.
3. Click **XZ**, then **Ortho**.
4. Drag in one pane. The other panes follow the crosshair.

![The three panes of Ortho](img/08/t01-ortho.png)

*The three panes of Ortho.*

NOTE: The rings in the middle of the slice are a fault of the scan. They are not a structure.

---

<a id="tutorial.2"></a>

## Tutorial 2: Find your way

[![Video 2: Find your way. A frame of the video with the title.](img/08/video-02.jpg)](video/02-find-your-way.mp4)

*Click the picture to play the video (2:10).*

Every tool in the program follows the same four rules. This tutorial shows them, then the colour palettes, and then what to send when something goes wrong.

**What this tutorial shows**

- Find the sections and the Advanced folds.
- Know which tool has the mouse, and stop it.
- Choose a colour palette.
- Send a report when something goes wrong.

**Before you start**

- Open a scan. Click the tab **3D view**.

### Sections and folds

1. Find the two headings **Look** and **Tools** in the side panel.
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
2. Leave **Keep the full paths** clear.
3. Click **Save...** and choose a place for the file.
4. Read the files before you send them. File names and class names stay.

![The window Save a report](img/08/t02-report.png)

*The window Save a report.*

---

<a id="tutorial.3"></a>
## Tutorial 3: Measure a structure

[![Video 3: Measure a structure. A frame of the video with the title.](img/08/video-03.jpg)](video/03-measure-a-structure.mp4)

*Click the picture to play the video (2:42).*

Measurements are made on flat slices, on the tab **Slices**. This tutorial measures one dense structure, first as a length and then as areas on several slices.

**What this tutorial shows**

- Measure a distance with a line.
- Outline a structure with the magic wand.
- Measure the same structure on more slices.
- Read its volume and export the table.

**Before you start**

- Open a scan. Click the tab **Slices**.

### Measure a length

1. In the **Slices** tab, click the slice number, type `245` and press `Enter`.
2. Click the bar of **Slice view** to fold it.
3. Hold `Ctrl` and turn the wheel over the bright structure.
4. Click **Line** and drag across the structure.
5. Read the length in the row. In the video it is 2.461 mm.

### Outline the structure

1. Click **Magic wand**.
2. Set **Tolerance** to `26` and **Smoothing** to `10`.
3. Type `Dense` in **Label new measurements as** and press `Enter`.
4. Click inside the structure.
5. Compare the outline with the edge of the structure, all the way round.

    If the outline spills out, lower **Tolerance**. If a part is missing, raise it. An outline that leaves a part out gives a volume that is too small.

6. Go two slices further and click again. Do this four times, up to slice 253.

![A magic-wand outline around the bright structure](img/08/t03-wand.png)

*A magic-wand outline around the bright structure.*

### Read the volume

1. Click **By label**.
2. Read the area and the volume of **Dense**. In the video: 27.31 mm² and 0.6966 mm³ for 5 slices.
3. Click **Export CSV...** for all measurements, or **Export summary CSV...** for the label totals.

NOTE: The volume is an estimate between the slices that you measured. It is not the volume of the whole structure.

![The totals of one label](img/08/t03-bylabel.png)

*The totals of one label.*

### Export the tables

1. Click **Export CSV...** to save each measurement.
2. Click **Export summary CSV...** to save the totals of each label.

---

<a id="tutorial.4"></a>
## Tutorial 4: Cut out a part of a scan

[![Video 4: Cut out a part of a scan. A frame of the video with the title.](img/08/video-04.jpg)](video/04-cut-a-part.mp4)

*Click the picture to play the video (2:13).*

A large scan is slow to work with, and often you need only one part. A crop region marks that part. The program saves it as a new scan, a substack. The original scan does not change.

**What this tutorial shows**

- Mark a part with a box.
- Turn it and look at the inside only.
- Draw an outline.
- Save the part as its own scan.

**Before you start**

- Open a scan. Click the tab **3D view**.

### Mark a part

1. In the **3D view** tab, open the section **Crop region**.
2. Click **Box**.
3. Type a name in **Name** and press `Enter`.
4. Drag the squares to move the sides. Drag the round handle to move the box.
5. Drag a coloured ring to turn the box.
6. Click **Only inside** to see what the program will save. Then click **All**.

To draw an outline, click **Freeform** and drag a line around a part. The outline goes through the whole volume.

![A box region with its handles and only the inside shown](img/08/t04-box.jpg)

*A box region with its handles and only the inside shown.*

### Save the part

1. Select the region in the list.
2. Click **Save substack...** and read the size.
3. When the scan is loaded at a reduced size, choose the full-resolution files.

    This example is complete, so the window has no such choice.
4. Click **Choose folder and save...** and select a folder.

    The program makes a new folder with the name of the region.

5. Click **Open the substack**.

    The part opens as its own scan. In the video it has 186 x 356 x 90 voxels. The voxel size is the same.

![The window Substack saved](img/08/t04-saved.png)

*The window Substack saved.*

---

<a id="tutorial.5"></a>
## Tutorial 5: Make a movie

[![Video 5: Make a movie. A frame of the video with the title.](img/08/video-05.jpg)](video/05-make-a-movie.mp4)

*Click the picture to play the video (2:23).*

The section **Movie** stores views as keyframes. The program moves smoothly between them and writes a movie file.

**What this tutorial shows**

- Make a full turn with one click.
- Make your own path with keyframes.
- Store a cut and the light in a keyframe.
- Export the movie as an MP4 file.

**Before you start**

- State: `specimen_02` is open. In **Render** > **Advanced**, **Window** is 0.12 to 0.90 and **ambient** in **Lighting** is 0.10. With less ambient light, you see a change of the light better.

### Make a turntable

1. In the **3D view** tab, open the section **Camera** and click **Iso**.
2. Open the section **Movie** and click **Turntable**.
3. Click **Play**.

    The volume turns until you click **Stop**.

### Make your own path

1. Click **Stop**. Open **Advanced** and click **Clear**.
2. Click **Add key**.
3. Hold `L`, drag to the left to move the light and click **Add key**.
4. Hold `Shift`, drag the top face of the box down and click **Add key**.
5. Turn the view and click **Add key**.
6. Click **|<**, then **Play**.

![The timeline with four keyframes](img/08/t05-timeline.png)

*The timeline with four keyframes.*

### Export the movie

1. Click **Export movie**.
2. Choose the size and the quality.
3. Click **Choose file and start...** and choose a name.

    The status bar shows the progress. Then the window **Export finished** opens.

4. Click **Play in web browser** or **Show in folder**.

![The window Export with Movie selected](img/08/t05-export.png)

*The window Export with Movie selected.*

---

<a id="tutorial.6"></a>
## Tutorial 6: Light in the 3D view

[![Video 6: Light in the 3D view. A frame of the video with the title.](img/08/video-06.jpg)](video/06-light.mp4)

*Click the picture to play the video (2:26).*

Light shades the surfaces in the 3D view, so that you see their shape. It changes the picture only.

**What this tutorial shows**

- See what light does to a surface.
- Set the direction with one click or with a ball.
- Move the light in the picture with the L key.
- Fix the light to the specimen.

**Before you start**

- Open a scan. Click the tab **3D view**.

### Set the light

1. In the section **Render**, clear **Light**, then select it again.
2. Click **Advanced**, then **Lighting**.
3. Click the number of **ambient**, type `0.1` and press `Enter`. The shadows get darker.
4. Click **Side**, then **Top left**.
5. Drag on the light ball to choose another direction.
6. Or hold `L` and drag in the picture.

![The light controls and the light ball](img/08/t06-light.png)

*The light controls and the light ball.*

### Fix the light to the specimen

1. In **Light moves with**, click **Specimen**.
2. Turn the view. The light stays on the same side of the specimen.
3. Turn back. Click **Camera**, then **Top left**.
4. Select **Point light** and make **distance** small. Only the parts that face the near light are bright.
5. Click **Reset** to set all light values back.

NOTE: Light works in **Composite** and **Isosurface** mode. It changes no measurement and no count.

---

<a id="tutorial.7"></a>
## Tutorial 7: Make an analysis project

[![Video 7: Make an analysis project. A frame of the video with the title.](img/08/video-07.jpg)](video/07-analysis-project.mp4)

*Click the picture to play the video (3:14).*

The tab **Analysis** counts objects and compares groups. It works in six numbered steps. Before the first step you make a project, and you check that your scans can show your objects.

**What this tutorial shows**

- What a project is and when you need one.
- The six steps of the Analysis tab.
- Check if a scan can show your objects.
- Plan the number of specimens.

**Before you start**

- You need the scans that you want to count. Do not open a project.

### Start the project

1. Click the tab **Analysis**. The start page shows.
2. Click **New project...**.
3. Type a name in **Name** and a folder in **Folder**.
4. Click **Add scans...** and select the scan folders.

### Check the voxel size

1. Type the diameter of your smallest object in **Smallest object to find, diameter**.
2. Read the resolution table. **Good** needs 8 voxels across. Below 4 voxels, do not count.

In the video, the value is 40 µm, a typical particle: 6 voxels across. The count then starts at 28 µm.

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

*Click the picture to play the video (3:05).*

Step 1 is optional, but look at it first. A mask keeps the voxels of some grey values. All later steps then skip the other voxels. When the grey value alone finds your objects, you can count them here, with no classifier.

**What this tutorial shows**

- Why the mask comes first.
- Set a threshold with the histogram and the methods.
- Use it as a mask.
- Count objects without a classifier.

**Before you start**

- Open the project of Tutorial 7 and one of its scans. The video uses `specimen_05`.

### Use a mask

1. Open the step **1 Mask**. The method **Otsu** keeps the sheet, not the air.
2. Read the percentage that is kept.
3. Click **Use as mask**.
4. Select **Show in 3D**. Blue is what the mask keeps. Then clear the check box.
5. Open the step **2 Train**. **Only inside the mask** is on.

![The step Train with a mask in use](img/08/t08-mask.png)

*The line below the closed step **1 Mask**, and the check box **Only inside the mask**.*

### Find the particles with a threshold

1. In the step **1 Mask**, click **Clear mask**.
2. Choose another **Method**, for example **2 levels**.
3. Drag the white line in the histogram until only the particles have a colour.
4. Open **Advanced** and type `20` in **Remove specks under**. The program then removes groups of fewer than 20 voxels.

**For each scan** sets what other scans get. **Method again** finds the limit of each scan. **Same numbers** uses the numbers of this scan. In **Advanced**, **Log scale** makes small groups of voxels visible in the histogram.

![The histogram and the kept particles on a slice](img/08/t08-threshold.png)

*The limit is at 206. Only the bright particles are kept.*

### Count without a classifier

1. Click **Count these objects**. The step **4 Count** opens.
2. Set the two size limits to 28 and 90 µm.
3. Open **Advanced** and clear **Clump rule** when your particles differ in size.
4. Look at the doubtful objects in the step **5 Review** before you save.

With the clump rule, the video shows 61. This is 25 single objects, and 36 particles that the program estimates from 10 large objects. The estimate is a guess from size, and it can be wrong. Here most large objects look like one particle. Without the rule, the count is 35 objects. The status bar keeps the first number of this count, 67. Read the number in the panel.

This works only when the grey value separates your objects from everything else.

![The count of the objects of a mask](img/08/t08-count.png)

*The count without the clump rule.*

---

<a id="tutorial.9"></a>
## Tutorial 9: Train a classifier

[![Video 9: Train a classifier. A frame of the video with the title.](img/08/video-09.jpg)](video/09-train-a-classifier.mp4)

*Click the picture to play the video (4:48).*

Grey value alone does not tell a particle from a hair: both are bright. A classifier can. A **class** is one kind of thing. You paint a few examples of each class, and the program learns what they look like.

**What this tutorial shows**

- What a class and a classifier are.
- Paint a few strokes of each class.
- Teach the difference between a particle and a hair.
- Correct mistakes and save the classifier.

**Before you start**

- Open the project of Tutorial 7.

### Add a class

1. Open the scan, then the step **2 Train**.
2. Click **Add class...**, click **Class 4**, click **Rename** and type `Hair`.

A class is one kind of thing. Here the classes are Particle, Specimen, Background and Hair.

### Paint the first strokes

1. Click **Paint** and make the brush small with `Shift` and the wheel.
2. Click **Particle** and paint in two particles.
3. Press `2` with the pointer on the slice, and paint the specimen wall.
4. Press `3` and paint the air and the hollow part.
5. Press `4`, zoom in with `Ctrl` and the wheel, and paint along two hairs.

![The first strokes of four classes](img/08/t09-strokes.png)

*The first strokes of four classes.*

### Train and correct

1. Click **Live update**. Each voxel of the slice gets a class.
2. Go to another slice and look for mistakes.
3. Where a hair has a particle in its middle, paint Hair there.
4. Where the wall has the class Particle, paint Specimen there.
5. Where a dark gap has the class Hair, press `3` and paint Background.

    Paint beside the wall and in the air too.
6. Where a particle has the class Hair, press `1` and paint it. Particles of different sizes teach more.
7. Click **Undo** when a stroke makes the picture worse.

Paint where two classes meet. The program learns the difference there.

![The slice before and after the Hair strokes](img/08/t09-hairs.png)

*The slice before and after the Hair strokes.*

### Save the classifier

1. Check slices without strokes. A few wrong specks can stay: the size limit of the count removes them.

    In the video, a thin band of Hair also stays along the wall.
2. Click **Live update** to stop.
3. Click **Save as new version**.

---

<a id="tutorial.10"></a>
## Tutorial 10: Start from proposed classes

[![Video 10: Start from proposed classes. A frame of the video with the title.](img/08/video-10.jpg)](video/10-propose-classes.mp4)

*Click the picture to play the video (3:29).*

Painting from nothing is slow. **Propose classes** finds groups of voxels that look alike, and you do not paint anything. You decide which groups mean something. On a real scan, make a [mask](#tutorial.8) first.

**What this tutorial shows**

- Let the program find groups of voxels.
- Why a mask comes first.
- Merge and name the groups, and make classes of them.
- Correct what the program got wrong.

**Before you start**

- Open a project in which nothing is painted, as after Tutorial 7.

### Why a mask comes first

Without a mask, most voxels of the scan are air, and the air takes groups that you need for the specimen. In the video, it takes two of the four groups: 55.5 % and 39.8 % of all voxels.

1. Open the scan, then the step **1 Mask**.
2. Click **Use as mask**. The start method **Otsu** keeps the bright voxels.

![The groups without a mask and with a mask](img/08/t10-mask.png)

*Left: without a mask, two groups are air. Right: with a mask, all groups are for the specimen.*

### Let the program propose groups

1. Open the step **2 Train** and click **Propose classes...**.
2. Make sure that **Only inside the mask** is selected.
3. Click **Propose**. The slice gets one colour for each group.
4. Look at the colours on more than one slice.

### Merge and name the groups

1. Look at what each group shows.

    In the video, group 1 is the thin and faint hairs. Groups 2 and 3 mix borders, holes and the middle of bright hairs.
2. Click the numbers of two groups that you want as one. Click **Merge**.
3. Type a name for each group.
4. Clear **Use as class** for a group that shows no single thing.

![The three groups after the merge, with their names](img/08/t10-groups.png)

*The three groups after the merge. The group **Mixed** does not become a class.*

The particles have the colour of the specimen wall. Both are bright, and the program sorts by brightness, not by kind.

### Make classes and add the missing one

1. Click **Use as classes**. The program makes the classes and paints some voxels of each. It does not train.
2. Click **Add class...** and give the class the name `Particle`.

    A class for the air is not needed inside the mask. The colours are not those of Tutorial 9. In the video, Hair is yellow, Particle is blue and Specimen is purple.
3. Click **Paint** and paint one stroke in each of two particles.
4. Click **Train now**.
5. Go to another slice. In the video, the middle of many hairs has the class Particle there.
6. Select **Hair**, paint some of these hairs and click **Train now** again.
7. Go on slice by slice, as in [Tutorial 9](#tutorial.9).

![The labels of the program and the result of the training](img/08/t10-classes.png)

*Left: the labels that the program painted, and two strokes in the particles. Right: after the training.*

NOTE: A proposal saves the first strokes. It is not a result. Check it like each other classifier.

---

<a id="tutorial.11"></a>
## Tutorial 11: Check a classifier

[![Video 11: Check a classifier. A frame of the video with the title.](img/08/video-11.jpg)](video/11-check-a-classifier.mp4)

*Click the picture to play the video (4:37).*

A classifier always gives an answer, also a wrong one. This tutorial shows four ways to judge it. The honest check is the important one: it tests the classifier on voxels that it did not learn from.

**What this tutorial shows**

- Compare the prediction with the scan.
- See where the classifier is not sure.
- Why one number reads too high, and what the honest check does.
- Test the classifier on another region.

**Before you start**

- Open the project of Tutorial 9. It has the classifier version 1.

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

In the video, 98 % of the held-out voxels are right. For the class **Particle**, the recall is 86 % and the precision is 72 %.

NOTE: The check tests only voxels that you painted. For all other places, look at the slices.

![The result of the held-out strokes](img/08/t11-check.png)

*The result of the held-out strokes.*

### Fourth way: another region

1. Open a second scan and click **Prediction** to hide the colours. Then paint strokes of each class.
2. Do not turn on **Live update**. These strokes only test, so ignore the warning about them.
3. Open the first scan and the step **3 Check**. Choose the second scan and click **Score on this scan**.

In the video, 99 % of the painted voxels in the second region are right. But only 48 of them are Particle, and a warning says that this is too few. The strokes were also at easy places.

A warning about grey values asks you to look at the slices of that scan. The third region of the video is a thin sheet. Almost the whole sheet has the class Hair there, because the classifier never saw a sheet.

![A warning about other grey values](img/08/t11-grey.png)

*A warning about other grey values.*

---

<a id="tutorial.12"></a>
## Tutorial 12: Use the neighbours

[![Video 12: Use the neighbours. A frame of the video with the title.](img/08/video-12.jpg)](video/12-use-the-neighbours.mp4)

*Click the picture to play the video (4:11).*

A classifier looks at one voxel at a time. Two switches let it use the voxels around. **Smooth the result** takes out single wrong voxels. **Second pass** learns again, and sees the first answers around each voxel. The video also shows a good score with a bad picture, and how you cure it.

**What this tutorial shows**

- Remove speckle with Smooth the result.
- Learn from the surroundings with Second pass.
- See a good score with a bad picture.
- Cure it with strokes where the classes meet.

**Before you start**

- Open a project with a classifier. The video uses one with fewer strokes than that of Tutorial 9: it has no Background strokes between the hairs.

### Look first

1. Look for small specks and ragged edges on a few slices.
2. Run **Check held-out strokes** and note the result.

### Smooth the result

1. In **2 Train**, open the list **Use the neighbours**.
2. Click **Smooth the result**. You do not train again.
3. To reach further, set **Smoothing radius (voxels)** under **Advanced**. The video does not show this.

Smoothing removes speckle. It can also remove objects of only a few voxels.

![A slice with and without smoothing](img/08/t12-smooth.png)

*A slice without and with smoothing.*

### Second pass

1. In the list, click **Second pass**.
2. Click **Train now**.
3. Open the step **3 Check** and click **Check held-out strokes** again.
4. Read the part **Changed by the neighbours**. Click **Show changed voxels** and look at the slice.

In the video, the check gives 97 % with and without the second pass. But a warning says that the second pass changed 14 % of this slice, and that only 1 of 1496 checked voxels changed in the same way. The green tint shows where: the gaps between the hairs were Background and are now Hair. No Background is painted there, so the score cannot show the mistake.

![The gaps between the hairs in green, and the warning of the step Check](img/08/t12-changed.png)

*The warning, and the changed voxels in green.*

When the step is closed, its line says "changed, not checked". This means: the score is not about these voxels.

### The cure: paint where the classes meet

1. Click **Paint here**. The step **2 Train** opens with the brush on.
2. Press `3` and paint short strokes of Background in the gaps between the hairs, in wide and in narrow gaps.
3. Click **Train now**.
4. Look at the same slice, and at a slice without strokes.
5. Open the step **3 Check** and click **Check held-out strokes** again.

After eight short strokes, most hairs in the video are separate, also on a slice without strokes. The check still gives 97 %. The warning about the changed voxels is gone. The warning about too few strokes of Particle stays.

![The second pass before and after the Background strokes](img/08/t12-cure.png)

*Left: before the strokes. Right: after eight strokes of Background.*

NOTE: No warning tells you every mistake. In the video, a dark rim beside the walls still has the class Hair. Always look at the slices.

**What it costs.** A run over a scan takes about 2 times as long and needs more memory of the graphics card. A program version before 0.4.0 cannot open such a classifier.

---

<a id="tutorial.13"></a>
## Tutorial 13: The prediction in 3D

[![Video 13: The prediction in 3D. A frame of the video with the title.](img/08/video-13.jpg)](video/13-prediction-in-3d.mp4)

*Click the picture to play the video (3:34).*

The slices show the classes one slice at a time. **Show in 3D** gives every voxel of the scan a class. In 3D you see mistakes that are hard to find slice by slice.

**What this tutorial shows**

- Colour the whole scan by class.
- Show one class only.
- Work on a part of a large scan.
- Export the class map and the masks.

**Before you start**

- Open the project of Tutorial 9. It has the classifier version 1.

### See the particles in Max intensity

1. On the tab **3D view**, set **Mode** to **Max intensity (MIP)**.
2. Set it back to **Composite**.

![The particles as white spots](img/08/t13-mip.jpg)

*The particles as white spots.*

### Colour the scan by class

1. Click the tab **Analysis**, open **2 Train** and click **Show in 3D**.
2. Wait until the picture shows **Colours: prediction**.
3. Select **Show only the checked classes**.
4. Clear the check boxes **Specimen** and **Hair**.

![Only the class Particle in 3D](img/08/t13-particles.jpg)

*Only the class Particle in 3D.*

### Look inside, or work on a part

1. On the tab **3D view**, open **Clipping** and set the Z range.
2. Return to **Analysis**. **Only inside the clip box** is selected. Click **Make the prediction again**.

    Only the voxels in the clip box get a class.

3. Reset the clip box, and make the prediction again.

The cut can show mistakes too. In the video, a thin layer on the wall of the hollow has the class Hair. It does not change the count of particles.

![A slab of the classes](img/08/t13-clip.jpg)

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

*Click the picture to play the video (4:33).*

Step 4, **Count**, makes objects from the voxels of one class. A count is not an answer yet. The limits decide which objects count, and you must look at what was missed.

**What this tutorial shows**

- Count the particles of the whole region.
- What the size and shape limits do.
- Why small particles are missed.
- Check against a list of marked particles.

**Before you start**

- Open the project of Tutorial 9. It has the classifier version 1.

### Choose the class and count

1. Open the step **4 Count**.
2. In **Count the class**, choose **Particle**.
3. Click **Count from the classifier result**.
4. Read the number and the lines below it.

![The count with the lines below it](img/08/t14-count.png)

*The count with the lines below it.*

### Set the limits

1. Type `90` in the second field of **One particle**.

    Between the two white lines, an object is one particle. A larger one is a clump.
2. Open **Advanced**, then **Shape limits**, to see the two shape limits.

### Find what is missed

1. Open **2 Train** and go to a slice with a small particle.

    In the video, only the core of one particle on slice 55 has the class Particle. The object is just under 28 µm, so the limit rejects it.

2. Paint two whole small particles as Particle.
3. Click **Train now**, then **Save as v2**.
4. Open **4 Count** and count again.

![A small particle with a core of the class Particle](img/08/t14-small.png)

*Slice 55 before the training: only the core of the particle at the pointer has the class Particle.*

### Turn off the clump rule

The program counts an object with over 1.6 times the usual volume as several particles. This is an estimate, a guess from size. When your particles differ in size, a large single particle counts too often.

In the video, 74 is 31 single objects and 43 particles that are estimated from 12 large objects.

1. Look at the violet objects in the 3D view.
2. When most of them are one particle, open **Advanced** and clear **Clump rule**.

In the video, 69 is 39 single objects and 30 estimated particles. Without the rule, the number is 48 objects, each counted one time.

![The counted objects in 3D](img/08/t14-result.jpg)

*The 48 counted objects in 3D.*

### Compare and save

1. Compare the places of the objects with a list of particles that you marked before.
2. Click **Save result**.

In the video, 38 of the 42 marked particles are in the count. The other four are too long or too small for the limits. The count of 48 also holds 10 objects that are not among the 42. With version 1, only 33 of the 42 were in the count.

---

<a id="tutorial.15"></a>
## Tutorial 15: Count all scans and review

[![Video 15: Count all scans and review. A frame of the video with the title.](img/08/video-15.jpg)](video/15-review-a-count.mp4)

*Click the picture to play the video (4:11).*

**Run on all** counts every scan with the same classifier and the same limits. Then comes step 5, **Review**: the program lists the objects that it is not sure about, and a person decides.

**What this tutorial shows**

- Count all other scans with one click.
- Decide about the objects that the program is not sure about.
- What the review does not show.
- Export the objects.

**Before you start**

- Open the project of Tutorial 14. For the video, `specimen_06` to `specimen_14` were added with **Add scans...**.

### Run on all

1. In **All scans**, click **Run on all...**.
2. Click **Run**. The program counts each scan and saves its result.
3. Read the warnings about grey values.

In the video, the clump rule is off, so each number counts objects. The scans `specimen_10` and `specimen_14` count 0. That is a result, not an error. Look at such a scan before you use its number.

![The table after the run](img/08/t15-run.png)

*The table after the run.*

### Review the first scan

1. Click the scan, then open the step **5 Review**.
2. Click a row of the queue. The slice view goes to its slice.

    When you zoomed in, move the view to the object.
3. Click **Slices** in the bar over the picture when you are not sure.
4. Decide about the object:

| What you see | What you do |
|---|---|
| The program is right. | Press `A`. |
| It is no particle. | Press `R`. |
| It is one particle that a limit rejected. | Click **It is one**. |
| Particles touch in one object. | Type the number and click **It is N**. |

The field for the number starts at 2. In the video, no object of the queue holds two particles, so **It is 2** is not clicked. One object in the wall is doubtful. The video rejects it.

![The queue of the step Review](img/08/t15-review.png)

*The queue of the step **5 Review**. The least certain object is first.*

![A long particle that a limit rejected](img/08/t15-long.png)

*This bright particle is long, so a limit rejected it.*

### Save the reviewed count

1. Open the step **4 Count** and click **Save result**.

### What the review does not show

In the video, the count goes from 48 to 49. 41 of the 42 marked particles are now in it. The other 8 of the 49 are not on that list.

The queue lists only objects that the program is not sure about. An object that a limit rejects with certainty is not in it.

![A particle that is not in the count](img/08/t15-missed.jpg)

*A particle that is not in the count.*

To see it, click its number in the table **All objects** and then **Slices**. In the video it is object 13, of the class elongated.

### Export the objects

1. Click **Export table...** for one line for each object.
2. Under **Advanced**, click **Export object volume...**.

---

<a id="tutorial.16"></a>
## Tutorial 16: Pick and count by hand

[![Video 16: Pick and count by hand. A frame of the video with the title.](img/08/video-16.jpg)](video/16-pick-by-hand.mp4)

*Click the picture to play the video (3:07).*

For bright objects in one scan you need no training and no project. You find a view that shows only the objects, pick a few, and let the program find the others.

**What this tutorial shows**

- Find a view that shows only the particles.
- Try the analysis without a project.
- Pick some particles, let the program find the others.
- Set the size limits and look at the doubtful objects.

**Before you start**

- Close the project. Open one scan on the tab **3D view**.

### Show only the particles

1. On the tab **3D view**, set **Mode** to **Isosurface**.
2. Type `204` in the first **Window** field of **Colours**.

![Only the bright objects stay](img/08/t16-isosurface.png)

*Only the bright objects stay.*

### Pick, then find

1. Open **Analysis** and click **Try on this scan, no project**.
2. Open the step **4 Count**, then **By hand**.
3. Click **Wand** and click three particles of a usual size.

    In the video, the number is then 5 for 3 picked objects: for 2 large ones, the program guesses from size.

4. Click **Find all like these**.

![The picked and found objects](img/08/t16-found.png)

*The picked objects are amber, the found ones pale blue. Violet objects count as clumps.*

### Set the limits and look at the doubtful objects

1. Set the limits to 28 and 90 µm.
2. Open **Advanced** and clear **Clump rule** when your particles differ in size.
3. Open the step **5 Review**.
4. Click a row, look at the object, and press `A` or `R`.

In the video, 53 is 22 single objects and 31 particles that are estimated from 10 large objects. A guess from size can be wrong. Without the rule, the count is 32 objects.

29 of the 36 marked particles of this scan are in the count. Of the other 7, six are too small for the limit and one is too long.

![The count after the search](img/08/t16-count.png)

*The count without the clump rule.*

### Keep the result

Without a project you can click **Export table...**. To save a count, open a scan of a project.

---

<a id="tutorial.17"></a>
## Tutorial 17: Compare groups

[![Video 17: Compare groups. A frame of the video with the title.](img/08/video-17.jpg)](video/17-compare-groups.mp4)

*Click the picture to play the video (4:16).*

Step 6, **Compare**, shows one dot for each scan and asks a question: do the groups differ? The test answers how often chance alone would give such a difference. It cannot say that two groups are the same.

**What this tutorial shows**

- Put the scans into groups.
- See when there are too few scans.
- Read the dot plot, the test and the pairs.
- Export the numbers with their origin.

**Before you start**

- Open the project of Tutorial 15. Each scan has a count.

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

In the video, the medians are 119 and 9.5 particles, and p is 0.00433. Two thin sheets count 0. That is a result, not an error, but look at such scans. This is an example, not a finding. The regions come from one specimen. The classifier learned from a hairy part only, and that alone can make a difference between the groups.

A large p-value does not show that the groups are the same.

![The dot plot with the test](img/08/t17-compare.png)

*The dot plot with the test.*

### Group the scans in a second way

1. In **All scans**, click **Add factor...**.
2. Type the factor name and its groups, then choose a group for each scan.
3. In **Compare**, choose the factor in **Group by**.
4. Read the pairs in the column **p (Holm)**.

The Kruskal-Wallis test says that a group differs, not which one. In the video its p is 0.00173, but no pair is below 0.05 after the correction. The groups are too small.

![The table of pairs](img/08/t17-pairs.png)

*The table of pairs.*

### Export the numbers

1. Open **Advanced** to read where the numbers come from.
2. Click **Export table...**.

---

<a id="tutorial.18"></a>
## Tutorial 18: Updates, sharing and speed

[![Video 18: Updates, sharing and speed. A frame of the video with the title.](img/08/video-18.jpg)](video/18-updates-sharing-speed.mp4)

*Click the picture to play the video (2:18).*

This tutorial is for a group that shares projects, and for the person who installs the program.

**What this tutorial shows**

- Get a new version and go back.
- Share a project with another person.
- Test the speed of your computer.

**Before you start**

- You need a project that another program has open, for example on a second computer.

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

On the test computer of the video, it is about 660 million voxels each second, with two graphics cards.

---

<a id="see-also"></a>
## See also

- [Get started](01-get-started.md)
- [3D view](02-3d-view.md)
- [Slices](05-slice-view.md)
- [Measure](06-measure.md)
- [Analysis](09-analysis.md)
