# Steps of tutorials 1 to 6 for chapter 8

These parts take the place of the same parts in `08-tutorials.md` (draft). The steps agree with the videos of
`feat/tutorials-viewer`. Lengths are in the table at the end. Do not link to this file from the manual.

## Change in the table "The 18 tutorials"

- Tutorial 5 now uses `specimen_02` (it was `specimen_01`).

## Tutorial 1: Look at a dataset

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

### Cut into the volume

1. Open the section **Camera** and click **Bottom**, then **Iso**.
2. Open the section **Clipping**.
3. Hold `Shift` and drag the top face of the box down.
4. Click **Reset box** to remove the cut.

### Look at slices

1. Click the tab **Slices**.
2. Turn the wheel over the picture to change the slice.
3. Click **XZ**, then **Ortho**.
4. Drag in one pane. The other panes follow the crosshair.

NOTE: The rings in the middle of the slice are a fault of the scan. They are not a structure.

## Tutorial 2: Find your way

No change of the steps.

## Tutorial 3: Measure a structure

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

### Read the volume

1. Click **By label**.
2. Read the area and the volume of **Dense**. In the video: 27.31 mm² and 0.6966 mm³ for 5 slices.
3. Click **Export CSV...** for all measurements, or **Export summary CSV...** for the label totals.

NOTE: The volume is an estimate between the slices that you measured. It is not the volume of the whole structure.

## Tutorial 4: Cut out a part of a scan

### Mark a part

No change of the steps.

### Save the part

1. Select the region in the list.
2. Click **Save substack...** and read the size.
3. When the scan was loaded at reduced size, choose the full-resolution files. This example is complete, so the window has no such choice.
4. Click **Choose folder and save...** and select a folder.

    The program makes a new folder with the name of the region.

5. Click **Open the substack**.

    The part opens as its own scan. In the video it has 186 x 356 x 90 voxels. The voxel size is the same.

## Tutorial 5: Make a movie

**What this tutorial shows**

- Make a full turn with one click.
- Make your own path with keyframes.
- Store the light and a cut in a keyframe.
- Export the movie as an MP4 file.

**Before you start**

- State: `specimen_02` is open. In **Render** > **Advanced**, **Window** is 0.12 to 0.90 and **ambient** in **Lighting** is 0.10. With less ambient light, you see a change of the light better.

### Make a turntable

No change of the steps.

### Make your own path

1. Click **Stop**. Open **Advanced** and click **Clear**.
2. Click **Add key**.
3. Hold `L`, drag to the left to move the light and click **Add key**.
4. Hold `Shift`, drag the top face of the box down and click **Add key**.
5. Turn the view and click **Add key**.
6. Click **|<**, then **Play**.

### Export the movie

1. Click **Export movie**.
2. Choose the size and the quality.
3. Click **Choose file and start...** and choose a name.

    The status bar shows the progress. Then the window **Export finished** opens.

4. Click **Play in web browser** or **Show in folder**.

## Tutorial 6: Light in the 3D view

### Set the light

1. In the section **Render**, clear **Light**, then select it again.
2. Click **Advanced**, then **Lighting**.
3. Click the number of **ambient**, type `0.1` and press `Enter`. The shadows get darker.
4. Click **Side**, then **Top left**.
5. Drag on the light ball to choose another direction.
6. Or hold `L` and drag in the picture.

### Fix the light to the specimen

1. In **Light moves with**, click **Specimen**.
2. Turn the view. The light stays on the same side of the specimen.
3. Turn back. Click **Camera**, then **Top left**.
4. Select **Point light** and make **distance** small. Only the parts that face the near light are bright.
5. Click **Reset** to set all light values back.

NOTE: Light works in **Composite** and **Isosurface** mode. It changes no measurement and no count.

## Lengths

| Tutorial | Video |
|---|---|
| 1 | 4:01 |
| 2 | 2:10 |
| 3 | 2:42 |
| 4 | 2:13 |
| 5 | 2:23 |
| 6 | 2:26 |
