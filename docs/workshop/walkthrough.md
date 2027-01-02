# From a CT scan to a comparison of groups: counting particles on a specimen with RVox

A hands-on workshop. Program: RVox 0.4.0. Time: about 2 hours.

You start with one large CT scan. You cut small parts out of it. You teach the program what a particle looks like. The program counts the particles in twelve parts, and you compare hairy parts with a thin sheet. At the end you have a table, a plot and a test, and you know what they show and what they do not show.

You do not need to know RVox. You do not need to know statistics.

| Part | What you do | Time |
|---|---|---|
| [1](#part-1) | Open the full scan and look around | 10 min |
| [2](#part-2) | Cut out a substack | 15 min |
| [3](#part-3) | Make a project and set the groups | 10 min |
| [4](#part-4) | Train a classifier | 25 min |
| [5](#part-5) | Check the classifier | 15 min |
| [6](#part-6) | See the prediction in 3D | 5 min |
| [7](#part-7) | Count and review | 15 min |
| [8](#part-8) | Count all substacks | 5 min |
| [9](#part-9) | Compare the groups | 15 min |
| [10](#part-10) | Export and report | 5 min |
| [11](#part-11) | Extra: pick by hand, without a classifier | 10 min |

[If something goes wrong](#trouble) and [the words of this text](#words) are at the end.

## Before you start

**How to read this text.** Each part first says *why* you do the step. Then come the steps. A step is one action. Words in **bold** are on the screen exactly as printed here. After the steps, **Result** says what you must see.

**Your numbers will differ.** The classifier learns from the strokes that you paint, and nobody paints the same strokes twice. The numbers under **Reference** come from one run with fixed strokes, made with this version of the program. Use them to see if you are in the right range. Do not try to hit them.

**The files.** The tutorials of the manual use twelve small regions with the names `specimen_03` to `specimen_14`. All regions come from one scan of one specimen. The full scan and the regions are not in this repository. For Parts 1 and 2, use a large scan of your own. For Parts 3 to 11, you can use your own regions too: the steps stay the same.

**The data.** One voxel is 6.68 µm wide. Small bright particles, roughly 30 to 65 µm across, sit on the hairs and on a thin sheet.

**The pictures.** Some pictures show the older version 0.3.0, where the same controls had other places. Follow the text.

**The videos.** Each part names the [video tutorial](../manual/08-tutorials.md) that shows the same steps.

**One rule for the whole day.** Look at the picture before you believe a number.

<a id="part-1"></a>
## Part 1: Open the full scan (10 min)

### Why

The full scan has 3712 x 3712 x 2511 voxels. In memory that is 34.6 GB, more than most graphics cards hold. But you do not need all of it to find your way. So the program can load a *reduced* copy: with the step 1/4 it keeps one voxel for each block of 4 x 4 x 4. The volume is then 64 times smaller and fits everywhere.

The price is detail. One voxel is now 26.7 µm wide. A particle of 40 µm is one or two voxels: you may see a bright dot, but you cannot count it. The rule of this workshop: **reduced to look around, full resolution to measure.**

The first picture will look like a grey cylinder, because the air around the specimen is not black: it has noise. You hide it with the **Window**, which sets the grey value where "nothing" ends. Then you use maximum intensity. This mode shows the brightest voxel on each line of sight. Bright, compact things such as particles become visible, also between hairs.

### Steps

1. Start RVox.
2. Click **File** > **Load options...**.
3. In the list **Decimation**, select **1/4**. Close the window.
4. Click **File** > **Open folder...**.
5. Select the folder of your scan. Click **Select Folder**.

   *A coarse preview comes first. Then the program loads the reduced volume.*

6. Read **Dimensions** and **Voxel size** in the section **Dataset**. Click **Advanced** in this section to see **Decimation** and **Pixel size**.

**Result:** **Decimation** is 1/4. **Voxel size** is four times **Pixel size**. **Pixel size** is the voxel size of the files.

![The load options with the step 1/4](img/01-load-options.png)

*The load options after the load, in the version before 0.4.0. They are now in a window of their own. **Result** is the size of the loaded volume.*

7. Open the section **Colours**.
8. Click the first number of **Window**. Type a quarter of the largest value, for example `64` of 255. Press `Enter`.

   *The air goes away.*

9. Open the section **Camera**. Click **Front**.
10. Drag with the left button in the picture to turn the volume.
11. Drag with the right button to move it. Turn the wheel to zoom.
12. Open the section **Render**. In the list **Mode**, select **Max intensity (MIP)**.
13. Look for small white dots on the hairs.
14. In the list **Mode**, select **Composite** again. Click **Front** again.

**Reference:** A scan of 2511 slices (18.7 GB) took 27 seconds from a fast disk at this step. The program used 1.4 GB of memory.

*Video: Tutorial 1, Look at a dataset.*

<a id="part-2"></a>
## Part 2: Cut out a substack (15 min)

### Why

A *substack* is a small scan that you cut out of a large one. You cut for three reasons. You get back the full resolution, because a small part fits into the memory. You compare like with like, for example a piece of a hairy part with a piece of the sheet. And you work faster.

But the cut is also a **decision about the result**. A box around the place with the most particles gives a high count. So decide *before* you look closely which places you take, how large they are and how many. Write this down. In a real study, use the same rule for each specimen, for example "the last 2 mm of each part".

The program knows three shapes. A **box** is simple, and its voxels are copied without any change. A **cylinder** follows a long part. A **freeform** outline is drawn by hand from one direction. When you turn a region, the program must calculate new voxels between the old ones, which smooths the values a little. You can also keep the original voxels.

### Steps: a box around one part

1. Click the headers of the open sections to close them. Open the section **Crop region**.
2. Click **Box**.

   *A box with handles shows in the picture.*

3. Click the field **Name**. Type `my_region`. Press `Enter`.
4. Drag the round handle in the centre until the box is on the part that you want.
5. Drag the square handles until the box holds the part.
6. Turn the volume by a quarter with a left drag beside the handles.
7. Correct the depth with the handles.

![A box in the 3D view with its handles](../manual/img/02/crop-handles.jpg)

*The handles, shown on the built-in test volume: 1 moves the box, 2 moves one side, 3 turns the box.*

8. In the row **Voxels**, select **Only inside**.

   *You see only what the program will save.*

9. Select **All** again.
10. Click **Save substack...**.

CAUTION: The window has two choices. The one that is selected at the start saves the coarse voxels that are loaded. Then you cannot count particles in the substack.

11. Select **From the full-resolution files. The program reads them again.**

12. Read the size in the window.
13. Click **Choose folder and save...**. Select an empty folder of your own.

**Result:** The window **Substack saved** gives the name and the size. **Reference:** a box of 640 x 560 x 752 voxels has 270 MB and took 36 seconds.

![The window Save substack with the choice of the full-resolution files](../manual/img/02/crop-window.png)

*The window for a turned region. For a full-resolution substack, select the second choice.*

14. Click **Close**.

### Steps: look at your substack

CAUTION: The program keeps the step **1/4** for each scan that you open from now on. Set it back to **1 (full)** now. If you forget this, all later parts work on coarse voxels.

1. Click **File** > **Load options...**. In the list **Decimation**, select **1 (full)**.
2. Click **File** > **Open folder...**. Select the folder of your substack.
3. Read **Voxel size** in the section **Dataset**. It must be 6.68 µm, or the voxel size of your files.
4. In the section **Colours**, set the first number of **Window** to `64`. In the section **Render**, set **Mode** to **Max intensity (MIP)**.

**Result:** The particles are now clear, compact spots.

*Video: Tutorial 4, Cut out a part of a scan.*

### If you have time: a cylinder or a freeform region

- **Cylinder:** click **Cylinder**. Drag a coloured ring to tilt it along a long part. When you save it, the window asks what to do with the turn. Select **Turn the substack with the region**.
- **Freeform:** set **Projection** in the section **Camera** to **Orthographic**. Click **Freeform**. Draw a line around a part. Then turn the volume and drag the square handles at both ends towards the part.

NOTE: A freeform region goes through the whole scan until you make it shorter. In our test, a small outline without this correction gave 3712 slices and 1.1 GB.

For the next parts, use the twelve regions. They were cut with boxes, at full resolution.

<a id="part-3"></a>
## Part 3: Make a project and set the groups (10 min)

### Why

A *project* is a folder that remembers your work: the list of scans, their groups, your strokes, the classifier and the counts. The scans stay where they are. The program does not change them.

Before you count, ask two questions. The program helps with both.

**Can the scan show the object?** A particle of 40 µm is 40 / 6.68 = 6 voxels wide. The program calls this **Count only**: you can count such objects, but you cannot trust their size, and you cannot separate two that touch. Below 4 voxels, an object looks like noise.

**Are there enough samples?** A test needs several samples in each group. With 3 and 3, no result of this test can be below p = 0.05, however large the difference is. [Part 9](#part-9) explains why. The time to find this out is before the scan, not after it.

### Steps

1. Click the tab **Analysis**. Click **New project...**.
2. Click **Name**. Type `particle_study`.
3. Click **Browse...** and select an empty folder of your own.
4. Click **Add scans...**. Select the twelve folders in your data folder. Hold `Shift` to select many.
5. Click the number next to **Smallest object to find, diameter**. Type `20`. Press `Enter`.

   *All rows say **Too coarse**.*

6. Type `40` in the same field. Press `Enter`.

   *The row ×1 says **Count only**. The rows ×2 and ×4 say **Too coarse**.*

7. Click **Planned specimens in each group**. Type `3, 3`.

   *A warning: "With 3 and 3 specimens the smallest possible exact p is 0.1".*

8. Type `6, 6` in place of it.

   *The warning goes away.*

9. Click **Create project**.

![The window New analysis project with twelve scans and the table for 40 µm](img/06-new-project.png)

*The three small pictures show how the scan sees one round object of 40 µm at the steps 1, 2 and 4.*

Now tell the program which scan is in which group:

10. Click the bar **Project** at the top of the panel to open it. Click **Groups...**.
11. Click the field **name of a new group**. Type `Hairy part`. Press `Enter`.
12. Type `Thin sheet`. Press `Enter`.
13. Click **Close**.
14. In the table **All scans**, in the column **Group**, select **Hairy part** for `specimen_03`, `04`, `06`, `07`, `08` and `09`.
15. Select **Thin sheet** for the other six.

NOTE: After the first scan of the second group, an amber box warns that the groups are too small. The box moves the table down. Look at the name of the row before you click.

**Result:** The opened bar **Project** shows two groups with 6 scans each. The amber box is gone.

![The table All scans with twelve scans in two groups](img/07-datasets.png)

*The table **All scans**. **6 across** means 6 voxels across the smallest object.*

The steps **1 Mask** to **6 Compare** are in the panel at the right, in the order of the work. This workshop does not use a mask. Tutorial 8 shows it.

*Video: Tutorial 7, Make an analysis project.*

<a id="part-4"></a>
## Part 4: Train a classifier (25 min)

### Why

Why not simply count all bright voxels? Because the wall of the specimen and the hairs are bright too. In one slice, a hair that is cut across is a small bright spot, just like a particle. Brightness alone cannot tell them apart.

So you show the program examples. A **class** is one kind of thing. You paint a few voxels of each class. For each voxel the program looks at the grey value and also at the surroundings: how smooth, how round, how long, at several sizes and in all three directions. From your examples it makes many simple decision trees. Each tree votes for a class, and the most votes win. This is a *classifier*.

**The hard part is hair against particle.** A hair goes on in the next slices; a particle ends. The program can use this, but only if you show it hairs that look like particles. The most useful strokes are therefore on the things that are *easy to confuse*, not on the easy ones.

**More paint is not better.** Voxels next to each other are almost the same. Ten short strokes at ten different places teach more than one large area.

### Steps: the classes

1. Click `specimen_03` in the table **All scans**, or in the opened bar **Project**.
2. Open the step **2 Train**.
3. In the bar over the picture, click the slice number. Type `90`. Press `Enter`.
4. Hold `Ctrl` and turn the wheel to zoom in.

   *You see the wall, many thin hairs and two white spots. The spots are particles.*

5. Click **Add class...**. Click **Class 4**. Click **Rename**.
6. Type `Hair`. Press `Enter`.

NOTE: The step **4 Count** has the list **Count the class**. Look at it before you count: it says which class the program counts.

**Result:** The list shows **Particle**, **Specimen**, **Background** and **Hair**.

### Steps: paint

1. Select **Paint**.
2. Hold `Shift` and turn the wheel on the slice until **brush radius, voxels** is `2.0`.
3. Click **Particle** in the list. Drag a short stroke inside each white spot.
4. Put the pointer on the slice. Press `2`. Paint two strokes on the wall of the specimen.
5. Press `3`. Paint one stroke in the air and one in the hollow part.
6. Set the brush radius to `1.0`.
7. Press `4`, zoom in, and paint along two or three long hairs. The stroke must lie on the hair, not in the dark gap beside it.

NOTE: A stroke must stay inside its thing. If a stroke goes over the edge, click **Undo** and paint it again.

![The slice with strokes of four classes, and the panel with numbers](img/08-strokes.jpg)

*After the first strokes.*

| No. | Control | Function |
|---|---|---|
| 1 | **Paint** | On: the left button paints. |
| 2 | List of classes | A click, or the keys `1` to `4`, selects the class. |
| 3 | **brush radius, voxels** | The size of the brush. |
| 4 | **Show** (before 0.4.0: **Overlay**) | What the colours on the slice show. |
| 5 | **Live update** | On: the program trains after each stroke. |

### Steps: train and correct

1. Click **Live update**.

   *The button turns green. After about one second, the slice has four colours.*

2. Go to slice `60`.

   *Here you look along the hairs. Each hair is a small spot. Some spots have a yellow core: the program calls the middle of the hair a particle. That is wrong.*

3. Press `4`. Paint a short stroke of hair on six or seven of these spots.

   *The yellow cores go away, also in spots that you did not paint. The real particle stays yellow.*

![Slice 60 before and after the correction: yellow cores in the hairs, then none](img/09-cores.jpg)

*Left: hairs with yellow cores. Right: after seven short strokes of **Hair**.*

4. Go back to slice `90`. Look for yellow on the bright wall. Press `2` and paint there.
5. Look at the dark gaps between the hairs. Where they have the class **Hair**, press `3` and paint short strokes of **Background**. Paint one stroke beside the wall and one in the air too.

   *Paint where two classes meet. The checks of Part 5 look at painted voxels only.*

6. Now make a mistake on purpose. Press `1` and paint along one hair.

   *Yellow edges show on almost all hairs. One wrong stroke can spoil the result.*

7. Click **Undo**.
8. Clear **Paint**. Go to slice `120`, where you did not paint.
9. Look: are the hairs green, the wall blue and the gaps purple?
10. If not, select **Paint** and correct the largest mistake. Then look at one more slice.
11. Click **Live update** to stop it.
12. Click **Save as v1**.

**Result:** The status bar says that version 1 is saved. **Reference:** 2108 painted voxels from 27 strokes.

*Video: Tutorial 9, Train a classifier. Tutorial 10 shows another start: the program proposes the classes.*

<a id="part-5"></a>
## Part 5: Check the classifier (15 min)

### Why

A classifier always gives an answer, also when it is wrong. You check it in four ways. Each one is harder to fool than the one before.

1. **Your eyes.** The **Wipe line** shows the slice and the prediction side by side.
2. **Out-of-bag check.** Each tree is tested on painted voxels that it did not learn from. This sounds fair, but it is not: the test voxel lies next to a training voxel of the same stroke, and neighbours are almost equal. It is like an exam with the practice questions. Expect a number near 100 %, and do not report it.
3. **Held-out strokes.** The program leaves out *whole strokes*, trains without them and tests on them. This is a fairer exam.
4. **Another scan.** You paint a few strokes on a substack that the classifier never saw. This is the nearest to real use.

For each class you get two numbers. **Recall**: of the voxels that you painted as particle, how many did the program find? Low recall means that you miss particles. **Precision**: of the voxels that the program calls particle, how many did you paint as particle? Low precision means that you count things that are no particles.

### Steps

1. Go to slice `60` of `specimen_03`.
2. In the step **2 Train**, open **Advanced**. In the row **Overlay**, click **Wipe line**.
3. Drag the round handle to the left and to the right. Compare each yellow spot with the slice below it.
4. Click **Wipe line** again. Click **Uncertainty**.

   *Yellow lines show around the hairs. Borders are always uncertain. A spot that is yellow all over needs more strokes.*

5. Click **Uncertainty** again.

![The wipe line: the plain slice at the left, the prediction at the right](img/10-wipe.jpg)

*Left of the line: the slice. Right of the line: the prediction.*

6. Read **Out-of-bag check** under **Training**.
7. Open the step **3 Check**.
8. Click **Check held-out strokes**.

**Reference:** Out-of-bag 100 % right. Held-out strokes 98 % right. For **Particle**: recall 86 %, precision 72 %. The lower table says why: 20 voxels of the wall got the class **Particle**.

CAUTION: The check only knows the voxels that you painted. A slice can look wrong next to a score of 98 %. Look at the slices.

![The table of the held-out strokes with recall and precision for four classes](img/11-heldout.png)

*The upper table: recall and precision. The lower table: what you painted (rows) against what the program answered (columns).*

NOTE: A warning such as "too few for a sure number (2 strokes)" is honest advice. Paint a third stroke at another place.

Now test on another part:

9. Click `specimen_04` in the opened bar **Project**. Open the step **2 Train**. Go to slice `251`.
10. Leave **Live update** off. Select **Paint** and set the brush radius to `1.0`.
11. Paint three or four short strokes of each class. These strokes are the right answers of the exam.

   *An amber line says that the classifier does not include the latest strokes. That is what you want here.*

12. Click `specimen_03` in the bar **Project**. Open the step **3 Check**.
13. Open the list **choose a scan** and select `specimen_04`.
14. Click **Score on this scan**.

**Reference:** 99 % right on a part that the classifier never saw. For **Particle**: recall 94 %, precision 100 %, from only 48 voxels.

CAUTION: The strokes on `specimen_04` are now in the project. When you train again, the classifier learns from them too. Then this scan is no longer a test. Use a third scan for the next test.

**The warning about grey values.** Click `specimen_05`. An amber box says that its grey values differ by 38 % from the training scan. The classifier uses grey values as they are, so such a warning can be serious: two scans with different reconstruction settings do not fit together. Here it is the same scan, but a thin sheet has no thick wall, so its typical "material" is darker. Now look at the slice: almost the whole sheet has the class **Hair**. The classifier never saw a sheet. **A warning is a question, not an answer.** Look for the reason, then look at the prediction.

*Video: Tutorial 11, Check a classifier. Tutorial 12 shows two switches that use the neighbours of a voxel.*

<a id="part-6"></a>
## Part 6: See the prediction in 3D (5 min)

### Why

A slice shows only a few of the objects. In 3D you see all of them at once, and mistakes have a *shape*: particles are separate blobs, but a wrong class on a wall is a sheet or a column of crumbs. You also use this step to export the classes for other programs.

### Steps

1. Click `specimen_03` in the bar **Project**. Click the tab **3D view**.
2. In the section **Colours**, set the first number of **Window** to `64`.
3. Click the tab **Analysis**. In the step **2 Train**, click **Show in 3D**.
4. Wait until the picture says **Colours: prediction**.
5. Select **Show only the checked classes**.
6. Clear the check boxes **Specimen** and **Hair**.

**Result:** Only yellow objects are left. The large ones are particles. The column of very small crumbs is not: it lies in the wall. The size limit of Part 7 will remove it.

![The region in maximum intensity and the same view with only one class](img/12-only.jpg)

*Left: **Max intensity (MIP)**. Particles in front of the bright wall cannot be seen. Right: only the class **Particle** of the prediction.*

To export the classes:

7. Click **Export prediction...**.
8. Select **Class map**, **Masks** or both. Read the size of the files.
9. Click **Choose folder and export...** and select a folder of your own.

**Reference:** 1650 files, 248 MB. A mask is 255 where the class is and 0 elsewhere. Most image programs can open it.

*Video: Tutorial 13, The prediction in 3D.*

<a id="part-7"></a>
## Part 7: Count and review (15 min)

### Why

The classifier gives a class to each *voxel*. You want *objects*. So the program joins particle voxels that touch into one object. Then rules decide what counts:

- **Size.** Smaller objects are debris: noise, crumbs, tips of hairs. The limits start from the 40 µm of your project.
- **Shape.** An object that is long and thin is a piece of a hair. **Elongation** is the longest axis divided by the shortest. A ball has 1.
- **Clumps.** When particles touch, they form one large object. The program tries to split them, but with 6 voxels across this is not reliable. So it also compares the volume of the object with a typical particle. Above 1.6 times the typical volume, the object counts as *several*.

The limits are your decision, and they change the number. Choose them once, with a reason, and use the same ones for all scans.

**The clump rule is the largest source of error in this example.** The particles have different sizes. A large single particle has more than 1.6 times the volume of a typical one, so the program counts it as 2 to 7. For such particles, switch the rule off: **Clump rule**, under **Advanced** of the step **4 Count**. Then each object counts one time, also when two particles touch.

### Steps: count

1. Open the step **4 Count**. Look at **Count the class**: it must be **Particle**. Click **Count from the classifier result**.

   *A large number shows after about one second. The program calls each object a "particle".*

2. Click the second number of **One particle**. Type `90`. Press `Enter`.

   *Some particles are larger than 50 µm. Now they are inside the limits.*

3. Open **Advanced**, then **Shape limits**. Look at the two histograms. Bright bars count, grey bars do not.
4. Close **Advanced**.

**Reference:** 74 with the limits 28 to 50 µm, 70 with 28 to 90 µm. 38 of the 70 are an estimate from 11 clumps.

Now look for particles that the program misses:

5. Open the step **2 Train**. Go to slice `57`.
6. Find a small particle with a pale core and a green edge, at the lower left.

   *Only its core got the class **Particle**. The edge got the class **Hair**. So the object is too small, and the size limit takes it out.*

7. Select **Paint**. Set the brush radius to `1.0`. Click **Particle**.
8. Paint the *whole* small particle. Do the same for one more, for example on slice `160`.
9. Click **Train now**. Look at slice `57` again.
10. Click **Save as v2**.
11. Open the step **4 Count**. Click **Count from the classifier result**.
12. Look at the violet objects in the 3D view. Most are one large particle.
13. Open **Advanced** and clear **Clump rule**. Close **Advanced**.
14. Click **Save result**.

![A small object before and after the correction: first with a pale core, then yellow](img/13-small.jpg)

*Slice 57, the lower left part. Left: version 1. Right: version 2.*

**Reference:** With version 2, 69 particles with the clump rule: 39 single objects and 9 clumps that count as 30. Without the rule: 48.

![The step Count with numbered lines](img/14-count.png)

*The step **4 Count** in the version before 0.4.0, with the clump rule.*

| No. | Control or line | Meaning |
|---|---|---|
| 1 | Large number | The count of this scan. |
| 2 | **In 9 clumps** | Nine objects count as several. Without the clump rule, this line is 0. |
| 3 | Histogram | The diameter of each object. The white lines are the size limits. |
| 4 | **One particle** | The size limits as numbers. |
| 5 | **Save result** | Only a saved result takes part in the comparison. |

Think about this: 70 with version 1 and 69 with version 2 look equal. But they are not the same objects. **A similar number does not mean the same objects.**

### Steps: review

1. Open the step **5 Review**.

   *The queue lists the doubtful objects, the least certain first.*

2. Click the first row. The view moves to the object.
3. Click **Slices** in the bar over the picture if you are not sure. Then click **3D**.
4. Decide with one of these controls:

| Your answer | Do this |
|---|---|
| It is one particle. | Click **It is one**. |
| It is two that touch. | Click **It is 2**. |
| The program is right. | Press `A`. |
| It is no particle. | Press `R`. |

5. Go on until the section says **Nothing to review**.

CAUTION: The decisions are a draft until you save them. The comparison does not use a draft.

6. Open the step **4 Count**. Click **Save result** again.

**Result:** The mark **R** next to `specimen_03` in the bar **Project** has a colour. **Reference:** 19 objects to review. After the review the count is 49.

**What a review does not show.** The queue holds only objects that the program doubts. When the program is sure and wrong, you do not see it. In the reference, one clear particle is long, so the shape limit takes it out, and it never comes up. Look over the 3D view for bright objects without a colour.

**How good is 49?** We do not know: no person has counted this part by hand. A software assistant that helped to write this text marked the clear particles in a list of bright spots: 42 at the first look, 53 at the second. 41 of the 42 are in the reviewed count. Two looks, two numbers: near 28 µm nobody can say for sure what is a particle and what is the base of a hair. In a real study, one or two persons count a few parts by hand, without knowing the result of the program, and you report how well the numbers agree.

*Videos: Tutorial 14, Count with a classifier, and Tutorial 15, Count all scans and review.*

<a id="part-8"></a>
## Part 8: Count all substacks (5 min)

### Why

A comparison is fair only if each scan is counted in the same way. **Run on all** uses one classifier version and one set of limits for all scans. It is also fast. The danger is the same as its strength: a mistake of the classifier goes into all scans at once. The classifier learned from one hairy part only, and it never learned what a sheet looks like. So look at some sheets after the run.

### Steps

1. Open **All scans**, below the six steps.
2. Click **Run on all 12...**.

CAUTION: Do not select **All 12 scans**. It counts the scan that you reviewed again, and your decisions are lost.

3. Keep **Only scans without a current result (11)** selected.
4. Click **Run**.
5. Wait for **Counted 11 of 11 scans**. Click **Close**.
6. Click `specimen_13` in the table. Open the step **4 Count** and look at its objects.

**Result:** Each row has a number in the column **Count**. The run took about 10 seconds in our test. Ten lines warn about grey values, for the reason of Part 5.

![The table All scans after the run: a count for each scan](img/15-counts.png)

*After the run and the review. Only one scan is reviewed.*

**Reference:**

| Hairy part | Count | Thin sheet | Count |
|---|---|---|---|
| `specimen_03` (reviewed) | 49 | `specimen_05` | 44 |
| `specimen_04` | 36 | `specimen_10` | 0 |
| `specimen_06` | 107 | `specimen_11` | 7 |
| `specimen_07` | 131 | `specimen_12` | 12 |
| `specimen_08` | 149 | `specimen_13` | 35 |
| `specimen_09` | 165 | `specimen_14` | 0 |

NOTE: Mixing one reviewed count with eleven that are not reviewed is not fair either: the review changes a count. We do it here because of the time. In a real study, review all scans or none. Select **Hide group names while I label and review** before you do it. Then you do not know the group, and you cannot favour the result that you hope for.

*Video: Tutorial 15, Count all scans and review.*

<a id="part-9"></a>
## Part 9: Compare the groups (15 min)

### Why: first the dots

Each substack gives **one number**: its count. That number is one dot. The question is: do the dots of one group lie higher than the dots of the other?

**Look at the dots before you read any statistics.** They show how many samples there are, how far they spread, and if one odd sample makes the whole difference. No test can tell you that.

The white line is the **median**: the middle value. Half of the dots are above it and half are below it. One extreme value moves an average a lot, but the median very little.

### Steps: two groups

1. Open the step **6 Compare**.
2. Look at the dots. Do the two groups overlap?
3. Read **Test**, **U**, **p** and **Effect** next to the plot.
4. Read the grey notes below them.

![The step Compare with two groups, numbered](img/16-compare.png)

*The comparison of the reference.*

| No. | What | Meaning |
|---|---|---|
| 1 | Dots | One dot for each substack. |
| 2 | **median** | The middle value of the group. |
| 3 | **p** | See below. |
| 4 | **Effect** | See below. |
| 5 | **Where the numbers come from** (under **Advanced**) | Classifier, limits and filters. Each exported table has these lines. |

**Reference:** Medians 119 and 9.5. Mann-Whitney U 35, p 0.00433 (exact), effect -0.94. The picture is from the version before 0.4.0 and shows the counts with the clump rule.

### The Mann-Whitney test in plain words

**What it does.** Take each possible pair of one hairy part and one sheet. There are 6 x 6 = 36 pairs. In how many does the hairy part have more particles? Here in 35. That is **U**. If the kind of part made no difference, you would expect about 18.

The test uses only the *order* of the values, not how far apart they are. So it does not need values that follow a bell curve, and one extreme count cannot dominate it.

**What p means.** Suppose the names "hairy part" and "thin sheet" were dealt at random to the twelve counts. How often would the groups then be separated at least as clearly as here? There are 924 ways to deal twelve counts into two groups of six. In 4 of them the separation is as clear, or clearer. 4 / 924 = 0.00433. That is **p**.

**What p does not mean.** It is not the probability that there is no difference. It is not the size of the difference. It is not the probability that you are wrong. A *large* p does not show that the groups are equal: it can also mean that you have too few samples.

**Exact or approximate.** The program counts all ways when it can. Then it writes **(exact)**. For large groups, or when many values are equal, it can use a formula and writes that the value is approximate. For small groups, trust exact values.

**Why 3 against 3 can never work.** Six counts can be dealt into two groups of 3 in only 20 ways. The best possible result, all of one group above all of the other, is 1 of the 20. Its mirror, all below, is another 1. So the smallest possible p is 2 / 20 = 0.1. This is why the program warned you in Part 3. With 4 and 4 it is 2 / 70 = 0.029, with 6 and 6 it is 2 / 924 = 0.002.

**The effect size** says how clearly the groups are ordered, from -1 to +1. Here the first group wins 35 pairs and the second wins 1, so the effect is (1 - 35) / 36 = -0.94. The minus sign says only that the *second* group (the thin sheet) is lower. 0 means no order at all, 1 or -1 means no overlap. The name is *rank-biserial correlation*. The effect does not depend on the number of samples in the way that p does. Always report both.

### Steps: another question to the same data

1. In the list **Measure**, select **Mean particle diameter (µm)**.

   **Reference:** medians 38.55 and 37.66 µm, p 0.762. Two sheet parts have no particles, so they have no diameter and take no part.

2. Read the last note: a large p does not show that the groups are the same.
3. Select **Particles per specimen** again.
4. Select **Only reviewed counts**.

   *One dot is left, and there is no test. This is how much of the data a person has checked.*

5. Clear **Only reviewed counts**.

NOTE: **Particles per mm² of surface** has no value here that you can use. It needs a class that covers the surface of the specimen. On the sheets, this classifier calls most of the sheet **Hair**. In a real study, a count for each mm² of surface is often the better measure, because it does not depend on the size of the cut.

### Three groups: Kruskal-Wallis and the Holm correction

Two of the hairy parts are much wider than the others. So you can also make three groups.

1. Open **All scans**. Click **Add factor...**.
2. Type the name `Shape`. In **Groups**, type `Narrow hairy, Wide hairy, Sheet`.
3. Click **Add factor**. Click **Close**.
4. In the new column, select the group of each scan. **Wide hairy** is for `specimen_08` and `specimen_09`.
5. Open the step **6 Compare**. In the list **Group by**, select **Shape**.

**Reference:** Kruskal-Wallis H 8.52, p 0.00173 (exact), effect 0.77. For three groups the effect is another number (epsilon squared): 0 means no difference in order, 1 means the largest possible.

![The comparison of three groups with the table of the pairs](img/17-pairs.png)

*Three groups. The table **Pairs of groups** is below the plot.*

The **Kruskal-Wallis test** asks one question for all groups together: is at least one group different? It does not say *which one*. For that you read the table **Pairs of groups**.

Here is a trap. Each test has a small risk to give a low p by luck. With three tests, you have three chances to be fooled. The **Holm correction** pays for this: it makes the p-values larger. In short, the smallest p is multiplied by 3, the next one by 2, the last one by 1, and a later value never becomes smaller than an earlier one.

| Pair | p | p (Holm) |
|---|---|---|
| Narrow hairy and Wide hairy | 0.133 | 0.143 |
| Narrow hairy and Sheet | 0.0190 | 0.0571 |
| Wide hairy and Sheet | 0.0714 | 0.143 |

Use the column **p (Holm)**. No pair is below 0.05. The groups are too small: the group **Wide hairy** has 2 members. "At least one group differs, but we cannot say which" is a correct and complete answer.

Decide the groups *before* you see the counts. If you try several groupings and report the one with the smallest p, the p-value has lost its meaning.

<a id="limits"></a>
### The limits of this example

> **Read this box before you tell anybody about the result.**
>
> - **All twelve substacks come from ONE specimen.** They are not independent. The test treats them as if they came from twelve different specimens. So **this p-value shows how the tool works. It is not a finding about this kind of specimen.** The true number of independent samples is one.
> - **The substacks differ in size,** from 8.4 to 21.0 mm³. The program compares the count of each substack, not the count for each mm³. Here the sheets are the larger pieces and have fewer particles, so the size does not make the difference. But it could in your data. Cut all parts to the same size, or divide by a size that has a meaning.
> - **Nobody checked the counts by hand.** Only one of twelve counts is reviewed.
> - **Without the clump rule, two particles that touch count as one.** With the rule, a large particle counts as several. Neither is exact.
> - **The classifier learned from one hairy part only,** and from no sheet. It can be better on one group than on the other. That alone can make a difference between groups.
> - **A count is not an efficiency.** How many particles a part *holds* does not say how well it *collects* them.

**What a real study needs:**

- several specimens in each group, at least 4 and better 6 or more. If you compare two parts of the *same* specimens, the values belong together in pairs. Then ask for a paired test, which this program does not have.
- one number for each specimen. When you count three parts of one specimen, combine them first.
- the same scanner settings and the same reconstruction for all scans.
- a rule for the place and the size of the cut, written down before the count.
- a part of the scans counted by hand, by a person who does not know the group.

*Video: Tutorial 17, Compare groups.*

<a id="part-10"></a>
## Part 10: Export and report (5 min)

### Why

A number without its history is worth little. In half a year you will ask: which classifier, which limits, which scans? The exported table answers this. It has the values, the test and the lines of **Where the numbers come from**.

### Steps

1. In the step **6 Compare**, click **Export table...**. Select a folder and save the file.
2. Open one scan. In the step **4 Count**, click **Export table...**.

   *This table has one line for each object: place, diameter, shape, class.*

3. If you want the objects as a volume, open **Advanced** and click **Export object volume...**.
4. Click **Project** > **Close project**.

*Video: Tutorial 17, Compare groups.*

**What to write in a report**

| Item | Example from this workshop |
|---|---|
| Data | One specimen, voxel size 6.68 µm, 12 parts (6 and 6) of 8.4 to 21.0 mm³ |
| Program | RVox 0.4.0, classifier `particles` version 2, trained on 1 of 12 parts |
| Check of the classifier | 99 % right on a part that was not used in the training (717 voxels) |
| Limits | 28 to 90 µm, sphericity 0.6 or more, elongation 2.5 or less, no clump rule |
| Review | 1 of 12 counts reviewed |
| Result | Medians 119 and 9.5 particles for each part |
| Test | Mann-Whitney U = 35, n = 6 and 6, exact p = 0.0043, rank-biserial correlation -0.94 |
| Limits of the study | All parts come from one specimen: a demonstration, not a finding |

Show the plot with all dots, not only the medians.

<a id="part-11"></a>
## Part 11, extra: Pick by hand, without a classifier (10 min)

### Why

Training pays when you have many scans, or when other things are as bright as your objects. For **one** scan with objects that are brighter than all else, picking is faster. You click a few particles, and the program looks for more objects like them. On a thin sheet this works well, because the sheet is darker than the particles. On a hairy part it does not: the wall is as bright as the particles.

### Steps

1. Click **File** > **Open folder...**. Select `specimen_05`.
2. In the section **Camera**, click **Front**.
3. In the section **Render**, set **Mode** to **Isosurface**.
4. In the section **Colours**, set the first number of **Window** to `204` (0.8 of 255).

   *The sheet goes away. Only the brightest objects stay.*

5. Click the tab **Analysis**. Click **Try on this scan, no project**. Open the step **4 Count**, then **By hand**. Click **Wand**.
6. Click three particles of a usual size. Do not take the largest ones.
7. Click **Find all like these**.
8. Set **One particle** to `28` and `90`.
9. Open **Advanced** and clear **Clump rule**.
10. Open the step **5 Review**. Look at the doubtful objects.

**Result:** Picked objects are amber, found ones are pale blue, clumps are violet. **Reference:** 99 after the search, 53 with the limits, 32 without the clump rule.

![The picked and found objects on black](img/18-pick.jpg)

*After **Find all like these**. The sheet is hidden by the window.*

The classifier gave 44 for the same scan, without a review. Two methods, two numbers: 32 and 44. So **count all scans of a study in the same way**, and never mix picked counts with classifier counts.

NOTE: Without a project, the program does not keep this count. Click **Export table...** before you close it. To save a picked count, open the scan from a project.

*Video: Tutorial 16, Pick and count by hand.*

<a id="trouble"></a>
## If something goes wrong

| You see | Reason | Do this |
|---|---|---|
| The picture is a grey block or cylinder. | The noise of the air is visible. | Set the first number of **Window** in **Colours** to `64` (of 255). |
| The scan is coarse, or the voxel size is 26.72 µm. | The step **1/4** is still set. | Click **File** > **Load options...**. Set **Decimation** to **1 (full)**. Click **Reload with these options**. |
| "The volume could not be shown" | The volume is too large for the graphics card. | Select a larger step, or **Auto**. |
| A drag turns the crop region, not the view. | The pointer is on a ring. | Click **Undo** in **Crop region**. Drag beside the handles, or clear **Show regions and handles**. |
| A message says that the free memory is too small when you save a turned region. | The box around the region is large. | Make the region smaller, or select **Keep the original voxels**. |
| Nothing happens when you paint. | **Paint** is off, or the stroke is outside the slice. | Select **Paint**. |
| The keys `1` to `4` do nothing. | The pointer is not on the slice. | Move the pointer onto the slice. |
| The colours do not follow your strokes. | **Live update** is off. It goes off when you open a scan. | Click **Live update**, or **Train now**. |
| Everything is yellow after a stroke. | The stroke has the wrong class. | Click **Undo**. |
| The count is in the thousands. | The program counts the wrong class. | Look at **Count the class** in the step **4 Count**. |
| The count is far too high, with many clumps. | Large single objects count as several. | Clear **Clump rule** under **Advanced** of the step **4 Count**, or review the clumps and click **It is one**. |
| **Save result** is grey. | The classifier is not saved, or the scan is not in a project. | Read the line below the button. Save the classifier. |
| A scan has no dot in **Compare**. | It has no saved result, or no group. | Read the list **Scans without a value**. |
| "The project is in use" | Another program has it open. | Close the other one, or click **Open read-only**. |

Point at a control and wait: a short help text shows. Click the **i** in the bar of a section or a step for the manual.

<a id="words"></a>
## The words of this text

| Word | Meaning |
|---|---|
| voxel | One element of the volume: a pixel in 3D. |
| slice | One 2D picture of the volume. The program counts slices from 0. |
| substack | A small scan that you cut out of a large one. |
| class | One kind of thing: particle, specimen, hair, background. |
| classifier | The rules that the program learned from your strokes. |
| prediction | The class that the classifier gives to each voxel. |
| object | Particle voxels that touch each other. |
| clump | An object that counts as more than one. |
| median | The middle value of a group. |
| p-value | How often chance alone gives a difference as clear as yours. |
| effect size | How clearly the groups are ordered, from -1 to +1. |
| independent | Two samples are independent when one tells you nothing about the other. Two parts of one specimen are not. |
