# Analysis: count objects and compare groups

This chapter describes the **Analysis** tab. It shows how to count particles in many scans and how to compare groups of specimens. You make a project, train a classifier, count the objects of each scan and compare the groups. You can also count objects in one open dataset without a project.

The pictures in this chapter do not show the example dataset. They show a synthetic demo project (12 small scans in the groups A, B and C) and the built-in phantom. The numbers in the pictures are examples only.

**In this chapter**

- [The Analysis tab](#analysis)
- [What an analysis project is](#project)
- [The Project menu](#menu.project)
- [Analysis recipes](#recipe)
- [Make a project](#project.new.create)
- [Two programs on one project](#project.lock)
- [The project line and the groups](#project.info)
- [All scans](#scans)
- [Hide the group names](#scans.blind)
- [Step 1, Mask](#analysis.mask)
- [Step 2, Train](#train)
- [Show the prediction in 3D](#predict)
- [Export the prediction](#predict.export.start)
- [Step 3, Check](#train.check)
- [Step 4, Count](#count)
- [Step 5, Review](#count.review)
- [Step 6, Compare](#compare)
- [Limits](#limits-09)

<a id="analysis"></a>
## The Analysis tab

**In short:** The side panel of the **Analysis** tab has six numbered steps. One step is open at a time. The picture shows what the open step needs.

**Details**

![The Analysis tab with the step Train open: numbers point to the project line, a finished step, the open step, All scans and the bar over the picture](img/09/analysis-tab.png)

*The **Analysis** tab with a project. The step **2 Train** is open.*

| No. | Part | Function |
|---|---|---|
| 1 | Project line | The open project and the open scan. Click it to see the scans and the facts of the project. See [The project line](#project.info). |
| 2 | <a id="analysis.train"></a>Step **2 Train** | The open step. Click the bar to fold it. |
| 3 | A closed step | A click opens it and closes the step before. When the step is finished, a line below the bar shows its result in the colour of the step. When it is not finished, words at the right end of the bar say so. |
| 4 | <a id="scans.all"></a>**All scans** | Shows the [table of all scans](#scans) in the picture area, with **Run on all...**. |
| 5 | <a id="analysis.picture"></a>**Slices** / **3D** | Selects the other picture for the open step. |
| 6 | Bar over the picture | For slices: the plane, the slice and the window. They are the same as on the **Slices** tab. |

The steps are in the order of the work:

| Step | What you do | The picture |
|---|---|---|
| **1 Mask** | [Keep the voxels of some grey values](#analysis.mask). Use them as a mask, or count them as objects. You can leave this step out. | Slices |
| **2 Train** | [Paint some voxels of each class and train a classifier](#train). [Show the result in 3D](#predict). | Slices |
| **3 Check** | [Score the classifier](#train.check) on voxels that it did not learn from. [Compare the grey scales](#train.grey). | Slices |
| **4 Count** | [Count the objects](#count) from the classifier, or pick them by hand. | 3D |
| **5 Review** | [Decide about the objects](#count.review) that the program is not sure about. | 3D |
| **6 Compare** | [Compare the groups](#compare) of the project. | The plot |

You can open the steps in any order. When you open another step, the tool of the step before goes off. When you fold a step, its picture and its tool stay. See [Tools and the mouse](02-3d-view.md#tools-and-the-mouse).

The colours of the prediction and of the counted objects also show on the tabs **3D view** and **Slices**, so that you can make pictures and movies of them. Their controls are on the **Analysis** tab only.

<a id="analysis.start"></a>
### The start page

**In short:** Without a project, the tab shows a start page. Make a project, open one, or work on the loaded scan without a project.

![The start page of the Analysis tab with three buttons](img/09/start.png)

*The start page.*

| Control | Function |
|---|---|
| <a id="analysis.start.new"></a>**New project...** | Opens the dialog [New analysis project](#project.new.create). |
| <a id="analysis.start.open"></a>**Open project...** | Asks for the folder of a project and opens it. |
| <a id="analysis.start.try"></a>**Try on this scan, no project** | Shows the steps for the loaded scan. You can train, check, count, review and export tables. The program does not store the strokes, the classifier or the count. The steps **6 Compare** and **All scans** need a project. |
| <a id="analysis.start.recent"></a>**Recent projects** | Opens a project that you opened before. The tooltip shows its folder. |
| <a id="analysis.start.back"></a>**Back to the start page** | In the project line, while you work without a project. Your strokes and your count stay until you open another scan or close the program. |

<a id="project"></a>
## What an analysis project is

**In short:** An analysis project is a folder that holds a list of scans, their groups, the classifiers and the results. The scans stay where they are. RVox does not copy and does not change them.

**Details**

The work goes in this order:

1. [Make a project](#project.new.create) and add the scans. Give each scan a group.
2. [Train a classifier](#train): paint some voxels of each class on a few scans.
3. [Count](#count) the objects of each scan, and [review](#count.review) the doubtful ones.
4. [Compare](#compare) the groups.

The project folder holds these files. Do not change them by hand.

| File or folder | Contents |
|---|---|
| `project.json` | The name, the scans, the groups and the list of classifiers and results. |
| `project.json.bak` | The project file from before the last save. |
| `lock`, `lock.alive-...` | Who has the project open. They are there only while a program has it open. |
| `labels/` | The voxels that you painted, for each scan, and the names and colours of the classes. |
| `classifiers/` | One file for each saved version of a classifier. |
| `recipes/` | Saved project presets. RVox makes this folder when you save the first preset. |
| `results/` | For each scan: the class of each voxel, the object table and a record of how they were made. |
| `drafts/` | For each scan with work that is not saved: the [draft](#count.draft) of its count. |
| `count-limits.json` | The limits of the count that you set in this project. |

**Version note.** In the development version after RVox 0.4.0, repeated saves can leave extra result files and need more disk space. Version history and automatic cleanup are not available. Keep the whole project folder and do not prune its files by hand.

The project knows each scan by the place of its files. When you move the files of a scan, use [Relink](#scans.relink).

NOTE: **File** > **Save project...** stores one view of one dataset, including movie settings. It does not store an analysis project or the temporary measurement list. See [Viewing projects](07-menus-and-tools.md#menu.file.save-project). Export measurements to CSV before closing or changing the loaded volume.

### Move a study

1. Close the project in RVox. Copy the whole `.rvoxproj` folder and all scan data, including scanner logs and any companion files needed by volume files. The scans are outside the project folder. Keep their relative locations if you can.
2. On the other computer, choose **Project** > **Open project...** and select the analysis folder. Do not open its internal `project.json` with **File** > **Open project...**.
3. In **All scans**, use **Relink...** for each scan whose source is moved or changed and select its files again. Check the source state and open each scan.
4. Check **Voxel µm** in **All scans** and **Its voxel size** in the project line. Set the full-resolution voxel size when the files do not give it. In [Dataset](01-get-started.md#dataset), check the loaded voxel size and **Decimation** before counting. **Auto** can choose a different grid on another computer. Use **Load options...** and **Reload with these options** to select the intended step.

Use a separate copy of the project when testing an older RVox version.

<a id="menu.project"></a>
## The Project menu

**In short:** **Project** makes, opens and closes an analysis project, and adds scans to it.

**Details**

![The Project menu](img/09/project-menu.png)

*The **Project** menu while a project is open. Without a project, the last four items are grey.*

| Item | Function |
|---|---|
| <a id="menu.project.new"></a>**New project...** | Opens the dialog [New analysis project](#project.new.create). |
| <a id="menu.project.open"></a>**Open project...** | Asks for the folder of a project and opens it. The program loads the newest stored classifier. |
| <a id="menu.project.close"></a>**Close project** | Saves and closes the project. The loaded scan stays on the screen. The **Analysis** tab shows its start page. |
| <a id="menu.project.add-scans"></a>**Add scans...** | Asks for one or more scan folders and adds them. |
| <a id="menu.project.add-volumes"></a>**Add volume files...** | Asks for scans that are one file each (NRRD, MHD, TIFF, RAW) and adds them. |
| <a id="menu.project.blind"></a>**Hide group names** | See [Hide the group names](#scans.blind). |

A scan gets the name of its folder or file. A scan that is in the project already is not added again.

<a id="recipe"></a>
## Analysis recipes

**Version note.** Recipes are in the development version after RVox 0.4.0.

A recipe records analysis settings in a `.rvoxrecipe.json` file. It does not embed scan data or a trained classifier file. Use **Project** > <a id="menu.project.recipe-new"></a>**New recipe from current settings...** to start from the current settings, or **Project** > <a id="menu.project.recipe-open"></a>**Open recipe...** to edit a saved recipe. From **Review** > **Show method**, <a id="count.review.recipe"></a>**Create recipe...** starts from the saved result. Historical records can leave fields unknown.

The editor lists missing fields. Enter values you know, or use <a id="recipe.fill"></a>**Use current settings for missing fields...** to review and accept proposed values. A recipe with missing fields is a template. <a id="recipe.export-json"></a>**Export template...** saves it with the unknowns. Once complete, **Export recipe...** saves the recipe. The title can be changed independently of the settings. Current settings use the mask active on the fully loaded scan. A project mask offered for application is not included until you activate it. Without a fully loaded scan, mask and intensity are unknown.

For a classifier recipe, <a id="recipe.model-check"></a>**Check exact local model** checks for the recorded model. <a id="recipe.model-file"></a>**Check model file...** checks a selected file against the recorded identity and version. It does not import the model. A mask-only recipe needs no classifier. When you choose a different classifier, select the counted and specimen classes again.

<a id="recipe.check-scans"></a>With a project open, **Check selected scans...** opens a read-only check of the complete recipe against project scans. Select scans individually or use **Select all**, then choose **Start check**. Wait for other analysis or file operations to finish first. Expand each scan to read its blockers and advisories. The latest saved result's review status is also shown. The check verifies the exact registered model for a classifier recipe. Checking a separate model file does not register it for this check.

The **Recipe grid** predicts the output dimensions, sampling step and spacing from the recipe and scan header. Compare it with **Current load settings grid**, which uses the current load settings and limits. RVox predicts both grids without loading the volume. Check the source and output spacing and measured resolution. RVox uses the project spacing when known. Physical cleanup requires calibration. Fixed and frozen thresholds show recorded raw sample values. A per-scan automatic threshold remains pending the scan histogram.

The fingerprint compares sampled source data with the saved fingerprint, so a match cannot prove the entire scan is unchanged. Folder checks sample the ends of up to three files. For a linked file, detached data or other slices are not fingerprinted. A changed fingerprint is a blocker. A missing or unavailable reference is an advisory. **Stop check** cancels the check. Unfinished scans are marked **Not checked**, and model verification may be incomplete. Run it again for a fresh report. The check is a dry run and does not apply settings or produce analysis results. In blind mode it uses blind scan names.

With a project open, <a id="recipe.preset-save"></a>**Save project preset** saves the editor settings under its title in the project. Saving the same title again makes a separate revision and keeps the earlier one. **Project** > <a id="menu.project.preset-open"></a>**Open project preset...** lists the presets, with storage IDs to distinguish duplicate titles. You can open presets in a read-only project, but cannot save them there. Older projects need no migration. The `recipes/` folder is made on the first preset save. Opening a project without presets shows an empty list.

<a id="recipe.export-methods"></a>**Export methods...** writes a readable text description of the recipe. Review its unknowns and settings before using it. A recipe describes settings and does not apply them or replay an analysis.

<a id="project.new.create"></a>
## Make a project

**In short:** Give a name, a folder, the scans and the diameter of the smallest object that you want to find. The dialog says if the scans can show such an object.

**Details**

![The dialog New analysis project with the resolution table and three pictures of a sampled object](img/09/new-project.png)

*The dialog **New analysis project**, with three scans and a smallest object of 40 µm.*

1. Click **Project** > **New project...**.
2. Type a name in **Name**.
3. Type a folder in **Folder**, or click **Browse...**. When the folder that you choose is not empty, RVox makes a new folder in it.
4. Click **Add scans...** and select the scan folders. You can also add scans later.
5. Optional: type the planned number of specimens of each group. See [Small groups](#project.groups.sizes).
6. Type the diameter of the smallest object in **Smallest object to find, diameter**.
7. Read the resolution table.
8. Click **Create project**. The program shows the table [All scans](#scans).

| Control | Function |
|---|---|
| <a id="project.new.name"></a>**Name** | The name of the project. |
| <a id="project.new.folder"></a>**Folder** | The folder for the project files. No scan is copied into it. |
| <a id="project.new.browse"></a>**Browse...** | Asks for the folder. |
| <a id="project.new.add-scans"></a>**Add scans...** | Adds scan folders. The list shows the voxel size and the size of each scan. |
| <a id="project.new.sizes"></a>**Planned specimens in each group** | One number for each group, for example `4, 4, 4`. The project does not store it. |
| <a id="project.new.diameter"></a>**Smallest object to find, diameter** | The diameter in micrometres. The size limits of the count come from it. The start value is 25 µm. |
| <a id="project.new.resolution"></a>Resolution table | For each load step: the voxel size, the voxels across the object and what works. |
| <a id="project.new.picture"></a>Three pictures | One round object as the scan sees it at the load steps 1, 2 and 4. |
| <a id="project.new.formula"></a>Formula | The calculation for load step 1, with your numbers. |
| <a id="project.new.cancel"></a>**Cancel** | Closes the dialog. No project is made. `Esc` does the same. |

The **Create project** button is grey until there is a name and a folder.

<a id="resolution-check"></a>
### The resolution check

**Voxels across** is the number of voxels that lie side by side across the smallest object:

`voxels across = diameter / (voxel size x load step)`

The load step is the decimation of the load: 1 keeps each voxel, 2 keeps each second voxel on each axis. See [Decimation](01-get-started.md#load.decimation).

| Voxels across | Verdict | Meaning |
|---|---|---|
| 8 or more | **Good** | You can count, split touching objects and measure sizes. |
| 4 to less than 8 | **Count only** | Touching objects and sizes are not reliable. |
| Less than 4 | **Too coarse** | Objects cannot be told from noise. |

Example: the smallest object is 40 µm and the voxel size is 5 µm.

| Load step | Calculation | Verdict |
|---|---|---|
| 1 | 40 / (5 x 1) = 8 voxels | Good |
| 2 | 40 / (5 x 2) = 4 voxels | Count only |
| 4 | 40 / (5 x 4) = 2 voxels | Too coarse |

When the voxel sizes of the scans differ, the table uses the largest one. The limits of 4 and 8 voxels are a rule of thumb.

CAUTION: Training and counting use the volume that is loaded. **Auto** decimation can load a large scan at a reduced size. Before you paint or count, click **Load options...** in the **Dataset** section and set **Decimation** to **1**. Click **Reload with these options**.

<a id="project.lock"></a>
## Two programs on one project

**In short:** Only one program at a time can change a project. A second program can open it read-only.

**Details**

![The dialog that names the holder of a project and offers to open it read-only](img/09/lock.png)

*The dialog shows what the lock holds: the user, the computer, the process and the time.*

When you open a project, RVox locks it. When you close the project or the program, RVox releases the lock. When another program has the project open, the dialog **The project is in use** shows.

| Control | Function |
|---|---|
| <a id="project.lock.read-only"></a>**Open read-only** | Opens the project to look at it. Nothing is written into the project folder. |
| <a id="project.lock.cancel"></a>**Cancel** | Does not open the project. `Esc` does the same. |

<a id="project.lock.note"></a>
In the read-only mode the project line shows **Read-only: nothing can be changed.** Each control that changes the project is grey, and its tooltip gives the reason. You can open scans, look at results, count, compare and export tables. You cannot paint, save, or change groups.

To change the project, close it in the other program. Then open it again with **Project** > **Open project...**.

**When a program crashed.** On the computer on which it ran, the next start opens the project at once. On another computer, the lock ends 1 hour after the last sign of life of the program. A program that is open gives this sign each minute.

CAUTION: The lock is a file in the project folder. A program that does not use it, or a person, can still change the files. A folder that shows new files late, for example a synchronised cloud folder, can let two programs in.

<a id="project.info"></a>
<a id="project.legend"></a>
## The project line and the groups

**In short:** The first bar of the side panel is the project. The line below it shows the name, the number of scans and groups, and the open scan. Click the bar to see the scans by group. A click on a scan opens it.

**Details**

![The Project line, opened: the scans by group with their marks, the smallest object and the voxel size](img/09/project-line.png)

*The project line of the demo project, opened.*

Three marks show the state of each scan.

| Mark | Meaning |
|---|---|
| **L** filled | The scan has voxels that you painted. |
| **S** filled | The scan has a current result. |
| **S!** yellow | The result is older: another classifier version or other rules made it. |
| **R** filled | You reviewed the count. |
| **R…** yellow | A review is in progress. |
| A mark that is not filled | Not done. |

The legend also lists **S…** (running). This version does not show it on a scan.

| Control | Function |
|---|---|
| <a id="project.scan"></a>Row of a scan | Opens the scan. Its tooltip gives the state in words. |
| <a id="project.group"></a>Row of a group | Folds or unfolds the scans of the group. |
| <a id="project.add-scans"></a>**Add scans...** | Adds scans to the project. |
| <a id="project.groups"></a>**Groups...** | Opens the window **Groups and factors**. |
| <a id="project.info.diameter"></a>**Smallest object** | Its diameter. When you change it, the size limits change, and stored results show as "older". |
| <a id="project.info.voxel"></a>**Its voxel size** | The voxel size of the open scan at full resolution. Set it when the files do not give it. |
| <a id="project.info.folder"></a>**Folder** (under **Advanced**) | The project folder. |
| <a id="project.info.open"></a>**Open...** (under **Advanced**) | Opens another project. |
| <a id="project.info.save"></a>**Save** (under **Advanced**) | Writes the project file. The program also saves each change of the project at once. |

### Groups and factors

A **factor** is one way to group the scans, for example "Treatment". Its levels are the groups. A new project has the factor **Group** without groups.

![The window Groups and factors](img/09/groups-window.png)

*The window **Groups and factors**.*

1. Click **Groups...**.
2. Type the name of a group in the field below the factor. Press `Enter`.
3. Do this for each group, then click **Close**.
4. In the table **All scans**, choose the group of each scan.

You can also rename and delete groups and factors in this window.

| Control | Function |
|---|---|
| <a id="project.groups.level-name"></a>Field below a factor | The name of a new group. |
| <a id="project.groups.add-level"></a>**Add group** | Adds the group. |
| <a id="project.groups.factor-name"></a>**Name** (New factor) | The name of a new factor. |
| <a id="project.groups.factor-levels"></a>**Groups** (New factor) | The names of its groups, with commas between them. |
| <a id="project.groups.add-factor"></a>**Add factor** | Adds the factor. |
| <a id="project.groups.group-by"></a>**Group the scans by** | Shows only with two factors or more. It selects the factor of the project line and of **Compare**. |
| <a id="project.groups.close"></a>**Close** | Closes the window. |

### Rename a group or a factor

**In short:** **Rename** gives a group or a factor a new name. The scans stay in their group, and the stored results stay valid.

**Details**

1. Click **Rename** in the row of the group, or click **Rename factor**.
2. Type the new name. Press `Enter` or click **OK**.

A result does not hold a group name. Thus a rename does not change a count and does not make a result older. A table that you exported before keeps the old name.

| Control | Function |
|---|---|
| <a id="project.groups.rename-group"></a>**Rename** | Changes the name of this group. |
| <a id="project.groups.rename-factor"></a>**Rename factor** | Changes the name of the factor. |
| <a id="project.groups.new-name"></a>Name field | The new name. Two groups of one factor cannot have the same name. Two factors cannot have the same name. |
| <a id="project.groups.rename-ok"></a>**OK** | Keeps the new name. |
| <a id="project.groups.rename-cancel"></a>**Cancel** | Keeps the old name. `Esc` does the same. |

### Delete a group or a factor

**In short:** **Delete** removes a group. When the group has scans, the program asks first where they go. It never deletes a scan or a result.

**Details**

![The question before a group with scans is deleted](img/09/groups-delete.png)

*The group has 4 scans. You choose what happens to them.*

1. Click **Delete** in the row of the group.
2. Select **They have no group**, or select **Move them to** and a group.
3. Click **Delete group**.

A group without scans goes away at once. **Delete factor...** removes the factor and its groups. The scans lose their group of this factor. You cannot delete the last factor of a project.

| Control | Function |
|---|---|
| <a id="project.groups.delete-group"></a>**Delete** | Deletes this group. |
| <a id="project.groups.delete-factor"></a>**Delete factor...** | Deletes the factor. |
| <a id="project.groups.move-none"></a>**They have no group** | The scans stay without a group. **Compare** then leaves them out and names them. |
| <a id="project.groups.move-to"></a>**Move them to** | The scans go to the group that you choose. |
| <a id="project.groups.delete-yes"></a>**Delete group** / **Delete factor** | Deletes now. |
| <a id="project.groups.delete-no"></a>**Keep group** / **Keep factor** | Changes nothing. |

<a id="project.groups.sizes"></a>
### Small groups

**In short:** A rank test on small groups cannot give a small p-value. RVox says so as soon as it knows the group sizes, so that you can plan more specimens.

**Details**

![A warning about small groups under the planned group sizes](img/09/group-sizes.png)

*Three planned groups of 3. No pair of them can reach an adjusted p below 0.05.*

The warning shows in three places:

- In the dialog **New analysis project**, for the planned sizes that you type.
- In the window **Groups and factors**, for the scans in each group now.
- Above the table **All scans**, for the scans in each group now.

With two groups, the limit is 0.05 or more when both have 3 specimens or fewer. With three groups or more, the program uses the adjusted p-value of the pairs. These are the notes of the step [Compare](#compare), from the same calculation. [The test](#compare.test) explains the limit.

NOTE: **Compare** counts only the scans that have a value. A group can then be smaller than it is here.

<a id="scans"></a>
## All scans

**In short:** **All scans**, the last bar of the side panel, shows a table in the picture area. The table has one row for each scan: its group, its voxel size, its state and its count.

**Details**

![The table of all scans in the picture area, and the steps in the side panel](img/09/datasets.png)

*The table **All scans** of the demo project.*

Click a scan name to open the scan. Then open the step that you want to work on.

| Control | Function |
|---|---|
| <a id="scans.add"></a>**Add scans...** | Adds scan folders. |
| <a id="scans.add-factor"></a>**Add factor...** | Opens the window **Groups and factors**. |
| <a id="scans.run-all"></a>**Run on all...** | Counts the scans with the classifier in use or from the mask alone. See [Run on all](#run-on-all). |
| <a id="scans.search"></a>**Search scans** | Shows only the scans whose name or group has the words that you type. |

| Column | Meaning |
|---|---|
| <a id="scans.open"></a>**Scan** | The name. A click opens the scan. |
| <a id="scans.level"></a>**Group** | A list. Choose the group of the scan. There is one column for each factor. |
| <a id="scans.voxel"></a>**Voxel µm** | The edge of one voxel. "-" means that the files do not give it. Set it in the [project line](#project.info.voxel). |
| <a id="scans.resolution"></a>**Resolution** | The voxels across the smallest object at load step 1. See [The resolution check](#resolution-check). |
| <a id="scans.labels"></a>**Labels** | "yes" when you painted voxels on this scan. |
| <a id="scans.result"></a>**Segmentation** | The classifier version of the stored result, and "current" or "older". |
| <a id="scans.changed"></a>**Changed** | The share of the voxels whose class [Use the neighbours](#train.check.changed) changed in the stored result. The tooltip has the largest change. The column shows when a result has this number. |
| <a id="scans.count"></a>**Count** | The number of particles of the saved result. A clump counts as its estimated number. |
| <a id="scans.draft"></a>**draft** and a number, in **Count** | The count of a [draft](#count.draft): work on this scan that is not saved. |
| <a id="scans.review"></a>**Review** | "not yet", the number of objects that wait, or "reviewed". |
| <a id="scans.source"></a>**Source** | "found", "moved" or "changed". |
| <a id="scans.grey"></a>**Grey values** | The [grey-scale check](#train.grey): "same" or "differs", with the move of the levels. "not checked" until you open the scan or run it. |
| <a id="scans.relink"></a>**Relink...** | Shows when the files are moved or changed. Point the project at the files again. |
| <a id="scans.remove"></a>**Remove** | Takes the scan out of the project. The program asks first. |
| <a id="scans.remove.yes"></a>**Yes** | Removes the scan. The scan files, the labels and the result files stay on the disk. |
| <a id="scans.remove.no"></a>**No** | Keeps the scan. |

<a id="scans.counted-class"></a>
A line below the table names the class that the shown results counted.

<a id="run-on-all"></a>
### Run on all

**In short:** **Run on all...** counts one scan after the other, so that you do not open each scan yourself.

![The window Run on all scans over the table of all scans](img/09/run-all.png)

*The window **Run on all scans**. Two scans of the demo project have no result.*

It needs the smallest object of the project, and a saved classifier in use or a [mask](#mask.use). When the project has a mask rule, the program makes the mask of each scan and counts inside it. Without a classifier in use, it counts the [objects of the mask](#mask.count). A small window asks which scans to count. With a classifier, the run counts the class of [Count the class](#count.class), and the window names it. Each scan is counted with the same size limits, and each result is saved as with **Save result**. While the run goes, the progress shows above the table and the step **Count** is off. The closed bar **All scans** shows which scan is in work. A scan that fails does not stop the run. The reason shows at the end.

| Control | Function |
|---|---|
| <a id="scans.run-all.all"></a>**All scans** | Counts each scan again. |
| <a id="scans.run-all.missing"></a>**Only scans without a current result** | Counts the scans with no result or with an older one. This is the start choice. |
| <a id="scans.run-all.run"></a>**Run** | Starts the run. The open scan stays open. |
| <a id="scans.run-all.cancel"></a>**Cancel** (window) | Closes the window. Nothing is counted. |
| <a id="scans.run-all.stop"></a>**Cancel** (progress) | Stops the run. The scans that are finished stay saved. |
| <a id="scans.run-all.close"></a>**Close** | Takes away the lines about the last run. |

After stopping, open **Run on all...** again and choose **Only scans without a current result** to continue. Finished scans with current results are skipped. Scans with older results are counted again.

![The table of all scans after a run: a line with the number of counted scans above the table](img/09/run-all-done.png)

*After a run of all scans. Each scan has a current result, and no count is reviewed.*

**Version note.** In the development version after RVox 0.4.0, count labels are prepared separately and the result is saved after preparation succeeds. When you cancel, unfinished scans keep their previous saved results and finished scans stay saved. A save failure leaves the previous saved result available. Successful replacement still follows the rule below.

CAUTION: A new count replaces the stored result of the scan. The review decisions of the replaced result are lost, and the new count is not reviewed.

A run does not change [drafts](#count.draft). A scan with a draft still shows the draft when you open it. Click **Discard draft** to see the new result.

NOTE: The scans are loaded with your **Load options**. Set **Decimation** to **1** before the run, as for a single count.

<a id="scans.blind"></a>
## Hide the group names

**In short:** **Hide group names while I label and review** shows neutral scan names and no groups. Then you do not know the group of a scan while you paint and review.

**Details**

When you know the group, you can paint or decide in favour of the result that you expect. With hidden names, you cannot.

![The table with hidden group names](img/09/datasets-hidden.png)

*Hidden group names. The scans have the names **Scan 01** to **Scan 12**, and the group column is gone.*

- Turn it on or off with the check box above the table **All scans**, or with **Project** > **Hide group names**.
- The neutral names are the same each time. Their order does not follow the groups.
- The **Dataset** section and the status bar use the neutral name too.

CAUTION: The step **Compare** still shows the groups. An exported comparison table, the project folder and the log file hold the real names.

<a id="analysis.mask"></a>
## Step 1, Mask

**In short:** A threshold keeps the voxels of some grey values. Use them as a mask, so that training, prediction and the count skip all other voxels. Or count them as objects without a classifier. The step is optional.

**Details**

![The step Mask: the kept voxels are blue on the slice, and the panel shows the histogram, the method and the kept share](img/09/mask.png)

*The step **1 Mask** on the built-in phantom. The kept voxels are blue.*

1. Open the step **1 Mask**. The program finds a limit with the method **Otsu**.
2. Select another **Method**, or drag the white line in the histogram. The colour on the slice follows at once.
3. Select what to **Keep**.
4. Click **Use as mask** or **Count these objects**.

The program changes nothing in the scan. A mask is there only after you click **Use as mask**. The controls of this step do not take the mouse from the picture: you can move and enlarge the slice as always.

<a id="mask"></a>
### The limits and the method

![The histogram and the open list of the methods](img/09/mask-methods.png)

*The methods. The blue bars are kept.*

| Control | Function |
|---|---|
| <a id="mask.histogram"></a>Histogram | The number of voxels of each grey value of the loaded scan. The bars in colour are kept. Drag a white line to move a limit. A bar that is much higher than all others is cut at the top. |
| <a id="mask.limit"></a>**Grey values from**, **to** | The first and the last grey value that is kept. A change sets the method to **Manual**. |
| <a id="mask.method"></a>**Method** | How the program finds the limits. See the table below. |
| <a id="mask.clusters"></a>Field after **Clusters** | The number of classes, 2 to 6. |
| <a id="mask.keep"></a>**Keep** | **Above** keeps the bright side, **Below** the dark side, **Between** the values between two limits. **Between** is grey when the method has one limit only. |
| <a id="mask.classes"></a>**Class** | For a method with more than two classes: which classes are kept. Class 1 is the darkest. |
| <a id="mask.kept"></a>Percent **kept** | The share of the voxels of the scan that is kept. |
| <a id="mask.each"></a>**For each scan** | What the other scans of the project get. **Method again**: each scan gets its own limits from the method. **Same numbers**: each scan gets the limits of this scan. Limits that you set by hand are always the same numbers. |

| Method | Use it when |
|---|---|
| **Manual** | you know the limit, or no method fits |
| **Otsu** | the histogram has two groups, one dark and one bright |
| **2 levels** | the histogram has three groups, for example air, the specimen and dense particles |
| **Triangle** | there is one very large group and a long tail |
| **Li** | the bright part is small |
| **Yen** | the bright part is small and clearly brighter |
| **Clusters** | there are more groups. The program divides the grey values into this number of classes. |

Look at the slices before you use a limit. A method uses only the numbers of voxels, not their place.

<a id="mask.advanced"></a>
### Clean the mask

**Version note.** RVox 0.4.0 accepts a minimum in voxels. The development version also offers physical units, a resolution warning, a preview of removed objects and a tile estimate.

CAUTION: The development version saves a physical size limit as a version 2 mask rule. RVox 0.4.0 opens the project. It reports an error when it tries to rebuild that mask. Saving the project in RVox 0.4.0 can remove the physical size limit and the saved resolution estimate. Use a separate project copy with RVox 0.4.0.

![Mask size settings with a preview of 27 removed objects](img/09/mask-advanced.png)

*On this example scan, a sphere diameter of 30 µm gives a minimum of 15 voxels. The preview shows that the filter removes 27 single voxels.*

| Control | Function |
|---|---|
| <a id="mask.log"></a>**Log scale** | Shows the logarithm of the numbers in the histogram. Small groups of voxels are then visible. |
| <a id="mask.specks"></a>**Remove specks under** | Removes smaller groups in 3D. Two voxels can touch at a face, an edge or a corner. Set the minimum to 0 to keep all groups. |
| <a id="mask.specks.unit"></a>**Voxels** | Keep groups with at least this many loaded voxels. Set 2 to remove only isolated voxels. |
| <a id="mask.specks.volume"></a>**Volume (µm³)** | Keep groups with at least this volume in cubic micrometres. |
| <a id="mask.specks.diameter"></a>**Sphere diameter (µm)** | Keep groups with at least the volume of a sphere of this diameter. A thin fibre can have the same volume as a round particle. |
| <a id="mask.extent.long"></a>**Longest extent (µm)** | Keep a group if at least one side of its box reaches the minimum. This can keep long, thin groups. |
| <a id="mask.extent.short"></a>**Shortest extent (µm)** | Keep a group if all three sides of its box reach the minimum. The sides follow the scan axes. A thin diagonal group can have a large box. |
| <a id="mask.specks.spacing"></a>**Loaded voxel spacing** | The three edge lengths give the volume of one loaded voxel. The program rounds the minimum count up. |
| <a id="mask.resolution"></a>**Spatial resolution estimate (user entered)** | Enter the measured resolution in micrometres. Set 0 if you do not know it. The value controls a warning only. |
| <a id="mask.tiles"></a>**Estimate tile coverage** | With a trained classifier and a mask, estimate the part of the scan in the graphics card tiles. |
| <a id="mask.tiles.cancel"></a>**Cancel estimate** | Stop the estimate. The mask stays the same. |
| <a id="mask.holes"></a>**Fill holes** | Adds voxels that kept voxels close in on all sides, in 3D. |
| <a id="mask.grow"></a>**Grow by** | Adds all voxels within this distance of a kept voxel, at most 64 voxels. 0 turns it off. |
| <a id="mask.cancel"></a>**Cancel** | Stops the work. |

The steps run in the order of the table, on the whole scan. They start when you let go of a control. While they run, a line shows the work and the slice shows the threshold without them.

A mask with very many separate pieces can prevent the clean-up. If it fails, the program does not apply the new mask. Use narrower limits.

**Choose a unit.** A physical minimum needs a known voxel size. The project keeps the value and the unit. The program calculates the minimum count again for each loaded scan. At a voxel size of 2 µm on all axes, a volume of 80 µm³ needs 10 voxels. At 4 µm, the same volume needs 2 voxels.

The voxel spacing alone does not give the spatial resolution. **Use as mask** saves the resolution estimate for the open project scan. A warning shows if the selected equivalent sphere diameter is below the estimate.

<a id="mask.removed.preview"></a>
**Preview removed objects.** Set a minimum size and select this check box. The slice shows the effect of the size setting before **Fill holes** and **Grow by**.

<a id="mask.removed.legend"></a>
The colour key shows which groups stay and which groups the size setting removes. Read the number of removed objects and voxels. The percentage uses the voxels that passed the grey value limits.

<a id="mask.removed.only"></a>
Select **Removed only** to hide the groups that stay. Check the other slice directions. A single square on one slice can belong to a larger group on the next slice. Clear **Preview removed objects** to see the final result. Select **Use as mask** to apply it.

The tile estimate includes gaps inside tiles. If the program kept the original selection in memory, it can compare the coverage before and after clean-up. Device limits, display size and extra voxels for filters can change the work. The estimate does not give a time.

<a id="mask.use"></a>
### Use the mask

**In short:** **Use as mask** makes the mask of the whole scan in the background. The closed step then shows the method, the limits and the kept share in one line.

![The panel after Use as mask: a line names the mask in use, with the button Clear mask](img/09/mask-in-use.png)

*A mask is in use.*

| Control or line | Function |
|---|---|
| <a id="mask.state"></a>**In use** | The mask that is in force. It stays when you change the controls. Click **Use as mask** again to replace it. |
| <a id="mask.clear"></a>**Clear mask** | Removes the mask, and its rule from the project. |
| <a id="mask.show"></a>**Show in 3D** | Shows the kept voxels in the 3D view. Clear the check box to go back to the slices. For large scans the colour can have [a lower resolution](#predict.reduced) to save graphics memory. The mask does not change. |
| <a id="mask.again"></a>**Make the mask of the project** | Shows when the project has a rule and the open scan has no mask yet. |

![The kept voxels of the phantom in the 3D view](img/09/mask-3d.png)

*The kept voxels in the 3D view.*

With a mask:

- [Training](#train.inside) uses only the painted voxels inside the mask, and the slices have classes only there.
- [The prediction in 3D](#predict) skips the parts without a voxel of the mask. A voxel outside the mask has no class. Inside the mask, the classes are the same as without a mask.
- **Count from the classifier result** counts only inside the mask.

CAUTION: The classifier gives the voxels outside the mask no class. When the mask leaves out the specimen, the [surface rule](#count.surface) and the surface area do not see the specimen.

**In a project.** The project keeps the rule, not the voxels of the mask. When you open another scan, the program makes its mask at once if this takes less than about one second. For a larger scan, click **Make the mask of the project**. **Run on all** makes the mask of each scan. A stored result records the rule of its mask. When you use another mask or clear it, the older results show as older.

**Without a project.** The mask stays until you close the program or open another scan.

NOTE: When the scan is loaded at reduced resolution, the mask has this resolution too. A line at the top of the step says so.

<a id="mask.count"></a>
### Count the objects of the mask

**In short:** **Count these objects** makes objects of the kept voxels and counts them. You need no classifier and no training.

1. Set the limits so that only the objects have the colour. Remove small specks under **Advanced**.
2. Click **Count these objects**. The step **4 Count** opens and shows the progress.
3. Set the size limits, [review](#count.review) the objects and click **Save result**, as for a count with a classifier.

![The step Count with the objects of a mask: a line says that they are from the mask](img/09/mask-count.png)

*Two particles, counted from the mask. No classifier was used for this count.*

The step **Count** says that the objects are from the mask and names the rule. A mask has no classes, so the controls that need a class for the specimen are off. The step **Compare** has the choice **Results from the mask only**. To count all scans in this way, click **Use as mask**, and use [Run on all](#run-on-all) without a classifier in use.

You can use **Count these objects** without **Use as mask**.

<a id="train"></a>
## Step 2, Train

**In short:** A classifier gives a class to each voxel. You paint some voxels of each class on slice images, and the program learns from them.

**Details**

![The step Train after a training: painted strokes and the prediction on a slice](img/09/train.png)

*Three classes after some strokes. The strong colours are painted voxels. The light colours are the prediction.*

NOTE: The classifier uses the grey values as they are stored. Reconstruct all scans of a project with the same settings, so that one material has the same grey value in each scan. The program [checks the grey scales](#train.grey) and warns you.

1. Open a scan of the project, then open the step **2 Train**.
2. Click **Paint** or **Brush**. The brush is on until you press `Esc`, open another step or select another tab.
3. Click the class **Particle** and drag on some particles.
4. Press `2` with the pointer on the slice image. Paint some voxels of the specimen.
5. Press `3`. Paint some background. Include places near the particles and near the specimen.
6. Click **Live update** or **Train now**. Training never starts by itself.
7. Look at the prediction. Paint more where it is wrong.
8. Move to other slices and to other scans, and paint there too.
9. Click **Save as new version**, or **Save as v2** and so on.

The program saves the painted voxels, the class names and the class colours in the project by itself. It does not save the classifier by itself.

NOTE: A classifier can count before you save it, and without a project. To store that count in a project, save the classifier.

<a id="train.classifier"></a>
### Classes, brush and overlays

The controls **Name**, **This slice** / **3-D ball**, **Uncertainty**, **Wipe line** and **overlay opacity** are under **Advanced**.

| Control | Function |
|---|---|
| <a id="train.paint"></a>**Paint** | On: the left button paints on the slice. Off: the mouse moves the picture. |
| <a id="train.name"></a>**Name** | The name under which the classifier is saved. |
| <a id="train.class"></a>Class row | A click makes the class active. The number keys `1` to `9` do the same while the pointer is on the slice image. |
| <a id="train.class.color"></a>Colour square | The colour of the class. |
| <a id="train.class.voxels"></a>Voxel number | The painted voxels of this scan in the class. |
| <a id="train.class.add"></a>**Add class...** | Adds a class. |
| <a id="train.class.rename"></a>**Rename** | Gives the active class a new name. |
| <a id="train.class.remove"></a>**Remove** | Removes the active class and its painted voxels. The program asks first. |
| <a id="train.class.propose"></a>**Propose classes...** | Opens the window [Propose classes](#propose). |
| <a id="train.tool"></a>**Brush** / **Eraser** | The brush paints the active class. The eraser removes labels. A click on one of them also turns **Paint** on. |
| <a id="train.brush"></a>**brush radius, voxels** | 0.5 to 60. `Shift` + wheel on the slice image changes it too. |
| <a id="train.paint-in"></a>**This slice** / **3-D ball** | A flat disc on one slice, or a ball through several slices. |
| <a id="train.overlay.labels"></a>**Labels** | Shows the painted voxels. |
| <a id="train.overlay.prediction"></a>**Prediction** | Shows the class that the classifier gives to each voxel of the slice. |
| <a id="train.overlay.uncertainty"></a>**Uncertainty** | Shows where the classifier is not sure. Paint there next. |
| <a id="train.overlay.opacity"></a>**overlay opacity** | How strongly the colours cover the slice image. |
| <a id="train.undo"></a>**Undo** | Takes back the last stroke. |
| <a id="train.redo"></a>**Redo** | Paints the stroke again. |

![The uncertainty overlay on a slice image](img/09/train-uncertainty.png)

*The **Uncertainty** overlay. It is strong at the borders between the classes.*

<a id="train.overlay.wipe"></a>
### Wipe line

**In short:** **Wipe line** cuts the prediction with a vertical line that you drag. Left of the line is the plain slice image, right of it is the prediction.

**Details**

Use it to compare the prediction with the data below it, at the same place and the same zoom.

![A slice image with the wipe line: the plain slice at the left, the prediction at the right](img/09/train-wipe.png)

*The line has a round handle near the bottom. The painted voxels stay on both sides.*

1. Click **Advanced**. In the **Overlay** row, click **Wipe line**. The brush goes off: one tool is on at a time. The program turns **Prediction** on when **Prediction** and **Uncertainty** are both off.
2. Put the pointer on the round handle. The pointer changes into a double arrow.
3. Drag the handle to the left or to the right. The line follows.

| Control | Function |
|---|---|
| <a id="train.wipe.handle"></a>Round handle | Drag it to move the line. |

The line works in the XY, XZ and YZ planes and in each pane of the **Ortho** layout. Each plane has its own line. The line stays at the same place of the view when you step through the slices, zoom or move the image.

A press on the handle moves the line. A drag on another place moves the picture. `Esc`, another step or another tab takes the line away.

The classes have a function in the count:

- The objects to count are the voxels of one class. You choose it with [Count the class](#count.class). You can give your classes any names.
- A class with "specimen" in its name gives the surface area of the specimen.

<a id="propose"></a>
### Propose classes

**In short:** The program finds groups of voxels that look alike. You do not paint anything. You name the groups, use them as classes, and then correct them with the brush.

**Details**

Use it at the start of the work on a scan, when you do not know yet which classes the scan has.

![The window Propose classes and a slice with one colour for each group](img/09/propose-groups.jpg)

*Five groups of the built-in phantom. Group 1 is the air. Group 3 is only the border between the other parts.*

1. Open the step **2 Train** and click **Propose classes...**. The window opens.
2. Set **Number of groups**. Choose one or two more than you expect.
3. Click **Propose**. The program colours the slice and fills the table. This takes some seconds.
4. Move to other slices. The program colours them too.
5. Click the numbers of two groups that are one material. Click **Merge**.
6. Type a name for each group. Clear **Use as class** for a group that you do not want.
7. Click **Use as classes**. The program makes the classes and paints a few voxels of each.
8. Correct the labels with the brush and the eraser. Then click **Train now**.

![The same slice after a merge, with names in the table](img/09/propose-merged.jpg)

*Groups 2 and 3 are one group now. The groups have names.*

| Control | Function |
|---|---|
| <a id="propose.k"></a>**Number of groups** | 2 to 8. The start value is 4. |
| <a id="propose.use"></a>**Use** | **Features ticked in Advanced**: the [features](#train.features) of the classifier. **Grey value only**: the smoothed grey value. |
| <a id="propose.inside"></a>**Only inside the mask** | Shows when the scan has a [mask](#mask.use). On: the program looks at the voxels of the mask only, and the other voxels get no group. |
| <a id="propose.run"></a>**Propose** | Finds the groups. The work never starts by itself. Your classes and your labels do not change. |
| <a id="propose.cancel"></a>**Cancel** | Stops the work. |
| <a id="propose.group"></a>**Group** | The number and the colour. Group 1 is the darkest. Click a number to select the group for **Merge**. |
| <a id="propose.share"></a>**Share** | The share of the voxels in this group. It comes from a random sample, so it can be wrong by about 1 %. |
| <a id="propose.grey"></a>**Mean grey** | The mean grey value of the group, as stored in the scan. |
| <a id="propose.name"></a>**Name** | The name of the class. When you type the name of a class that you have, the group adds its labels to that class. |
| <a id="propose.tick"></a>**Use as class** | Only groups with a tick become classes. |
| <a id="propose.merge"></a>**Merge** | Puts the selected groups into one. You cannot undo a merge. Click **Propose again** to start again. |
| <a id="propose.show"></a>**Colour the slices** | Off: shows the plain slice. |
| <a id="propose.show3d"></a>**Show in 3D** | Gives each voxel of the scan its group and colours the 3D view. |
| <a id="propose.use-as-classes"></a>**Use as classes** | Makes the classes and paints the labels. The program does not train. |

![The 3D view with the groups Specimen, Shell and Dense ball](img/09/propose-3d.jpg)

*The groups in 3D, without the background. The groups are not classes, so you cannot export them.*

**The labels.** The program does not paint all voxels of a group. It selects at most 100 places for each group: 30 in the slice that you see, and 70 in the other slices. At each place it paints a spot of at most 13 voxels. The places are random, but only where a voxel clearly belongs to its group. Voxels that you painted before do not change. One click on **Undo** removes all these labels.

![A slice with small spots of labels in four colours](img/09/propose-labels.jpg)

*The new classes and their labels, before the training.*

**The classes.** The groups replace the three first classes when you did not paint, rename or train anything yet. After that, the groups are added to your classes.

**What is stored.** With a project, the program keeps the groups with the scan. They show again when you open the window. Without a project, they stay until you open another scan or close the program.

NOTE: The groups are a start, not a result. A group is not a class until you check it.

- The groups follow the grey value and the texture. They do not know what a thing is. Two materials that look the same are in one group.
- A border between a dark and a bright part has middle grey values. It can be a group of its own, or a part of a third material. Merge it, or clear its tick and paint the border yourself.
- A material with very few voxels gets a group only when its grey value is far from all others.
- The [mask](#analysis.mask) helps. Without the air, all groups are for the specimen.

The method is e-means, a fast form of k-means (Bessa and others, 2026). It looks at 262 144 random voxels. The same scan and the same settings give the same groups.

<a id="train.features"></a>
### Features

**In short:** The features are under **Advanced**. A feature is one measurement around each voxel, for example the grey value after smoothing. The classifier uses the features to tell the classes apart. The start selection is a good first choice.

![The features with their grid of kinds and sizes](img/09/train-features.png)

*The features: kinds in the rows, sizes in micrometres in the columns.*

| Control | Function |
|---|---|
| <a id="train.neighbourhood"></a>**Neighbourhood** | **2-D** looks at one slice. **3-D** looks at the slices above and below too. |
| <a id="train.scale"></a>**Scale in µm** | The size of the area that a feature looks at. The columns follow the voxel size. |
| <a id="train.feature.smoothed"></a>**Smoothed** | The grey value after smoothing. |
| <a id="train.feature.edge"></a>**Edge strength** | How fast the grey value changes. |
| <a id="train.feature.blob"></a>**Blob** | Responds to round bright or dark spots of about this size. |
| <a id="train.feature.ridge"></a>**Ridge and plate** | Tells lines and sheets from round shapes. |
| <a id="train.feature.texture"></a>**Texture** | How strong and how aligned the changes are. |
| <a id="train.features-on"></a>Number on | The number of features in use. More features take longer. |

<a id="train.features-old"></a>
### Large sizes

**In short:** A feature with a size above 4 voxels is computed on a smaller copy of the volume. This is much faster than the full volume and uses less memory of the graphics card.

**Details**

The program averages blocks of 2, 4, 8 or 16 voxels on each axis, computes the feature on this copy and enlarges the result again. The values are close to the values on the full volume, but not equal.

![The features with sizes of 16 voxels turned on](img/09/train-large.png)

*On this scan the last column is 160 µm, that is 16 voxels. These features are computed on a copy of a quarter of the size on each axis.*

A classifier that was saved before this rule keeps the old computation, so it gives the same classes as before. A line below the grid then says so. To use the new computation, change a feature and train again.

NOTE: A classifier that uses large sizes and was saved by this version gives slightly different classes in an older RVox version.

NOTE: Painted voxels of scans with different voxel sizes are not mixed for a large size when only one of the sizes is computed on a copy. A line below **Training** then names these scans.

NOTE: Large sizes still take more time than small sizes.

<a id="train.training"></a>
### Training

| Control or line | Function |
|---|---|
| <a id="train.neighbours"></a>**Use the neighbours** | Off at the start. **Smooth the result** takes out speckle. See [below](#train.neighbours.smooth). **Second pass** learns from the surroundings. See [Second pass](#train.neighbours.second). A line under the list says what the choice costs. |
| <a id="train.inside"></a>**Only inside the mask** | Shows when the scan has a [mask](#mask.use). It is on at the start. Only painted voxels inside the mask train, and only voxels inside it get a class, on the slices and in the 3D view. Strokes outside the mask stay. A line says how many voxels they have. Clear the check box to use the whole scan. |
| <a id="train.live"></a>**Live update** | Starts and stops training. It is off at the start. See below. |
| <a id="train.now"></a>**Train now** | Shows when **Live update** is off. Trains one time. |
| <a id="train.trained"></a>**Trained on** | The painted voxels, the number of scans and the time. |
| <a id="train.groups"></a>**Groups covered** | A check mark for each group that has a scan with labels in the classifier. It does not show with hidden group names. |
| <a id="train.oob"></a>**Out-of-bag check** | See below. |
| <a id="train.second"></a>**Second pass** | Shows when you chose a [second pass](#train.neighbours.second): whether it is trained, and how often it was right on strokes that its training did not see. |
| <a id="train.weakest"></a>**Weakest class** | The class that is wrong most often. Paint more of it. |
| <a id="train.device"></a>**Runs on** | The graphics card or the processor, and the time for one slice. |
| <a id="train.cancel"></a>**Cancel** | Stops a long training. **Live update** stays on. |
| <a id="train.predict"></a>**Count this scan** | Opens the step **4 Count**. There, use [Count from the classifier result](#count.from-classifier). |
| <a id="train.save"></a>**Save as new version** | Stores the classifier as the next version. The button shows the number, for example **Save as v2**. Older versions stay. See the warning below. |
| <a id="predict.show"></a>**Show in 3D** | Shows the classes in the 3D view. See [Show the prediction in 3D](#predict). |
| <a id="project.classifier"></a>**Saved versions** | With a project: the saved classifiers, the newest first. The words "in use" mark the one that the program uses. |
| <a id="project.classifier.row"></a>Name and version | A click makes this version the classifier in use. |

![The part Training with Only inside the mask on, and a line about painted voxels outside the mask](img/09/mask-train.png)

*One stroke is in the air, outside the mask. The program keeps it and does not use it.*

**Strokes that are not trained.** Strokes that you paint while **Live update** is off are not in the classifier. A warning below the save button then says: **The classifier does not include the latest strokes. Turn on Live update to train it.** When you save the classifier at that time, the status bar says that the saved version does not include the latest strokes. The program does not keep this warning after you close it.

**Live update.** When it is off, the program only stores the voxels that you paint.

1. Click **Live update**. The button gets a colour and shows **Live update: on**. The program trains at once if you painted voxels.
2. Paint. The program trains again after each stroke.
3. Click the button again. The program stops the run that is in progress, and it starts no new run.

While the program works, a spinner turns on the button. **Live update** goes off when you open a scan or a classifier. A trained classifier colours each slice that you show, also when **Live update** is off.

Training needs painted voxels of two classes or more. The classifier also learns from the labelled scans of the project that are not open. When their features or classes differ, a line names them.

**Read the out-of-bag check with care.** The classifier is a set of decision trees. Each tree learns from a part of the painted voxels and is tested on the rest. The line gives the share of right answers in these tests. It reads too high: painted voxels next to each other are very similar, so the test voxels are almost like the training voxels. For a more honest number, use the [Honest check](#train.check).

<a id="train.neighbours.smooth"></a>
### Smooth the result

**In short:** When single voxels or thin specks have the wrong class, choose **Use the neighbours: Smooth the result**. Each voxel then takes the class that its neighbourhood supports most. Large objects keep their shape.

![One slice without and with the smoothing: the single wrong voxels are gone](img/09/smooth.png)

*One slice of a noisy test volume: **Off** on the left, **Smooth the result** with radius 1 on the right.*

1. Train the classifier.
2. Open the list **Use the neighbours** in **2 Train**.
3. Click **Smooth the result**. The colours of the slice change. You do not train again.
4. To reach further, click **Advanced** and set **Smoothing radius (voxels)** to 2 or 3.

| Choice or control | Function |
|---|---|
| <a id="train.neighbours.off"></a>**Off** | Each voxel gets its class on its own. |
| <a id="train.neighbours.both"></a>**Both** | The [second pass](#train.neighbours.second), and then its result is smoothed. |
| <a id="train.smooth-radius"></a>**Smoothing radius (voxels)** | 1 (start), 2 or 3. The neighbourhood is a box of 3, 5 or 7 voxels on a side. |

**Details**

The trees of the classifier vote for each voxel. The vote of a class is the share of the asked trees that chose it. The program adds the votes of each class over the neighbourhood of the voxel. The voxel takes the class with the largest sum. All neighbours count the same. A voxel does not ask more trees than it needs for its own class.

- With the neighbourhood **2-D** of the [features](#train.features), the neighbourhood is a square in the XY slice. With **3-D** it is a box.
- Voxels outside the scan or outside the [mask](#mask.use) do not vote. A voxel outside the mask has no class.
- When two classes have the same sum, the voxel keeps the class that it has on its own.
- The setting works on the slices, on the prediction in 3D, on counts, on **Run on all** and on the scores of **3 Check**.
- The setting is saved with the classifier. After you change it, click **Save as v2** (the next number) to keep it. A classifier that is not saved gives counts that the project does not keep.
- A classifier that an older version saved has **Off**.
- Each count records how its classes were made. The line above the result then says **smoothed, radius 1 voxel**.
- An older RVox opens the classifier, but does not smooth.
- The **Out-of-bag check** is always without smoothing.

**Cost.** A run over a whole scan takes about a fifth longer at radius 1. A slice takes longer too: the program computes the slices above and below it (with **3-D**).

NOTE: Smoothing also removes real objects that are only a few voxels across. Compare the slice with **Off** before you count small objects.

<a id="train.neighbours.second"></a>
### Second pass

**In short:** Use a second pass when two classes look the same and only their surroundings tell them apart. The program first classifies as usual. Then it learns again, and this time it also sees the first result around each voxel.

![One slice after the first pass and after the second pass: the first pass mixes the colours of two kinds of shell, the second pass gives each shell one colour](img/09/second-pass.png)

*Synthetic objects with the same shell. Half of them have a bright core, half a dark one. **Off** on the left: the classifier guesses which shell it is. **Second pass** on the right: it learned that a bright core is inside the yellow shells.*

1. Paint the classes. Make what tells the classes apart a class of its own. In the picture, this is the bright core.
2. Open the list **Use the neighbours** in **2 Train** and click **Second pass**.
3. Click **Train now**. The program trains the first pass and then the second pass.
4. Look at a part of the scan where you painted nothing, and compare it with **Off**.

![The part Training with Second pass chosen, and the line Second pass with its score](img/09/second-panel.png)

*The line **Second pass** shows how often it was right on strokes that its training did not see.*

**When it helps**

| Case | Choice |
|---|---|
| Single wrong voxels, grey values that differ enough | **Smooth the result**. It costs less. |
| The same material in two places, and the place decides: a shell around a bright core, a layer next to another layer | **Second pass** |
| Small bright objects that count only when they touch a larger structure | **Second pass** |
| Three materials with three different grey values | **Off** or **Smooth the result**. A second pass gives almost the same result. |

A larger scale of a [feature](#train.features) can sometimes do the same. Then you must know which scale and which feature you need.

**Details**

- The second pass sees the features of the image and the votes of the first pass. It sees the votes at the voxel, and their mean over 2, 4 and 8 voxels around it. The program keeps these distances in micrometres for scans with another voxel size.
- For the training of the second pass, the program leaves whole strokes out of the first pass. So the second pass does not learn from votes that already know the answer. Paint three or more separate strokes of each class.
- The number in the line **Second pass** comes from strokes that neither pass has seen. The **Out-of-bag check** is that of the first pass.
- The other scans of the project with painted voxels take part. The program loads each of them for this. A line names a scan that it cannot load.
- Voxels outside the [mask](#mask.use) do not vote.
- The setting works on the slices, on the prediction in 3D, on counts, on **Run on all** and on the scores of **3 Check**. Each count records it: **with a second pass**.
- When you choose **Second pass** for a classifier that has none, nothing starts. The line says **not trained: click Train now**. Until then, you cannot save or count, because the result would be that of the first pass.
- When you change the list back to **Off**, the trained second pass stays until you train again, or open another scan or classifier.

**On the slices.** Two passes take time. On a large slice the program shows the first pass at once, with the text **First pass. Second pass...** in the corner of the slice. It replaces the colours when the second pass is ready.

**With Live update.** After each stroke, the program trains the first pass and shows it. When you stop for about one second, it trains the second pass.

**Cost.** A run over a whole scan takes about 2 times as long. The training takes a few seconds more. The graphics card needs about 5 to 10 GB of free memory for the run. With less, the program uses smaller parts, which takes longer.

NOTE: RVox 0.3.0 and older versions cannot open a classifier with a second pass. They show a message that says so.

NOTE: A second pass learns the surroundings that you painted. When a scan has objects in other surroundings, for example single objects without the structure next to them, their class can be wrong. Paint such places too.

<a id="train.check"></a>
## Step 3, Check

**In short:** The check leaves whole painted areas, or a whole scan, out of the training and then classifies them. The number that it shows is closer to what the classifier does on new data.

**Details**

![The step Check with the scores of held-out strokes: a line with the share of right answers, the number of voxels and strokes, a table by class and a table of answers](img/09/train-check.png)

*The score on held-out strokes, with the numbers of each class below it.*

A **stroke** here is a group of painted voxels of one class that touch each other. Two brush strokes that touch count as one, because their voxels are almost the same.

1. Paint two or more separate strokes of each class. Three or more are better.
2. Open the step **3 Check** and click **Check held-out strokes**. A progress bar shows. You can use the program during the check.
3. Read the line with the share of right answers, and the number of voxels and strokes below it.

The program makes up to 5 trainings. Each one leaves out some strokes and then classifies them. So each stroke is tested one time. A class with one stroke cannot be tested; a warning names it.

With a project, you can also score the classifier on another scan:

1. Paint some voxels on the other scan and wait until the program saved them (or close and open the scan).
2. Open a different scan.
3. Choose the other scan in the list next to **Score on this scan**, then click **Score on this scan**.

When the classifier learned from the chosen scan, the program first trains a second classifier without it. The line says which scans this second one learned from. The check uses the stored feature values of the painted voxels of that scan.

| Control or line | Function |
|---|---|
| <a id="train.check.strokes"></a>**Check held-out strokes** | Scores on held-out strokes of the open scan. It needs painted voxels of two classes or more. |
| <a id="train.check.scan"></a>List of scans | The other scans of the project that have painted voxels. |
| <a id="train.check.score"></a>**Score on this scan** | Scores on the painted voxels of the chosen scan. It needs a trained classifier. |
| <a id="train.check.cancel"></a>**Cancel** | Stops the check. |
| <a id="train.check.table"></a>Table of classes | **Voxels** and **Strokes** that were tested. **Recall**: of the voxels painted as the class, the share that got the class. **Precision**: of the voxels that got the class, the share that was painted as it. |
| <a id="train.check.confusion"></a>Table of answers | Each row is a painted class. Each column is the answer. The bold numbers are right answers. |

A warning shows when a number rests on little: a class with fewer than 3 strokes or fewer than 100 voxels. A line also names a class that you painted only far from the other classes. "Far" is twice the largest feature size, or 16 voxels or more with a second pass. The classifier then never saw the class next to another one. Paint it there too. "Out of date" shows when you painted, or changed the features or the classifier, after the check.

NOTE: The check still uses voxels that you chose. It does not tell how good the classifier is where you painted nothing. Look at the prediction on such places. With [Use the neighbours](#train.neighbours), the step tells you when this is important: see [Changed by the neighbours](#train.check.changed).

The title of a result names the setting of [Use the neighbours](#train.neighbours): **neighbours off**, **smoothed**, **second pass**, or **second pass and smoothed**. The check classifies with this setting. With a second pass, each training of the check trains both passes. **Score on this scan** then loads that scan, which takes longer.

<a id="train.check.changed"></a>
### Changed by the neighbours

**In short:** **Smooth the result** and **Second pass** change the class of some voxels. The step **3 Check** shows how many, and which classes. It warns when many voxels changed at places that the check does not know.

![One slice with the changed voxels in green between the hairs, and the same slice after four strokes in the gaps: the gaps are background again](img/09/check-changed.png)

*Synthetic hairs with gaps. On the left, the second pass gave the gaps the class **Hair**. The green tint shows the changed voxels. The check said 100 % right, because nobody painted in a gap. On the right, after four strokes in the gaps and a new training.*

**Details**

![The part Changed by the neighbours in the step Check, with the changes of the slice, the warning and the button Paint here](img/09/check-changed-panel.png)

*The warning says what changed, and how many checked voxels lie there.*

The program compares two results for each voxel: the class after the first pass alone, and the class with the neighbours. The part shows when **Use the neighbours** is not **Off**.

| Control or line | Function |
|---|---|
| **This slice** | The share of the voxels of the slice whose class changed. Below it are the three largest changes, for example "Background to Hair 15 %". |
| <a id="train.check.changed.only"></a>A change in the list | A click tints only the voxels of this change. A second click tints all changed voxels again. |
| <a id="train.check.changed.scan"></a>**Count the whole scan** | Counts the changes of the whole scan in the background. With **Only inside the mask**, it counts the voxels of the mask. |
| <a id="train.check.changed.cancel"></a>**Cancel** | Stops this count. |
| <a id="train.check.changed.covered"></a>**The check** | The number of checked voxels whose class changed. The check knows only these changes. |
| <a id="train.check.changed.warning"></a>The warning | Many voxels changed, and the check says nothing about them. |
| <a id="train.check.changed.paint"></a>**Paint here** | Opens **2 Train** with the brush on. The tint stays. |
| <a id="train.check.changed.show"></a>**Show changed voxels** | Tints the changed voxels on the slices. The square beside it has the colour of the tint. |
| <a id="train.check.changed.next"></a>**Next slice with many changes** | Goes to the next slice of this plane that has many changed voxels. It needs the count of the whole scan. |

When the warning shows:

1. Click **Show changed voxels** and look at the slice. Decide if the changed voxels have the correct class.
2. Click **Paint here**. Paint the correct class at some of these places, where the classes meet.
3. Click **Train now**.
4. Open **3 Check** and click **Check held-out strokes** again.

The warning goes when the change is gone, or when the check knows the change. In the second case, the number of the check tells you if the change is right.

**The rule.** The program warns when one change is large and the check does not cover it.

- A change is large when it has 5 % or more of the voxels. It is also large when it made 10 % or more of its new class, and has 0.5 % or more of all voxels.
- The check covers a change when enough of the checked voxels made it. "Enough" is 15 % of the share that the change has in the slice or in the scan. Example: a change of 20 % of a slice needs 3 % of the checked voxels.

A small change does not warn: smoothing takes out single voxels everywhere, also below your strokes. A large change that is right does not warn when you painted at such places.

**After the check.** The check also compares a sample of the scan: 64 boxes of 64 voxels on a side. A small scan is compared completely. Its result has a line, for example "About 18 % of the scan changed". When the check covers the larger changes but not a smaller one, the warning names the smaller one. When the step is closed, its line shows both numbers: "97 % right · 31 % changed, not checked".

**In stored results.** Each count with a classifier that uses the neighbours keeps the share of the changed voxels. The table [All scans](#scans) then has the column **Changed**, and **Compare** shows the share for each scan and in **Where the numbers come from**.

NOTE: With a second pass, "first pass" means the 32 trees that give the votes for the second pass. The result of **Off** uses all 100 trees. Some voxels at the border of two classes can differ between the two.

NOTE: The program does not know which class is right. A change without a warning can be wrong too.

<a id="train.grey"></a>
### Grey-scale check

**In short:** The program compares the grey scale of the open scan with the scans that the classifier learned from. When they differ, a warning shows with the numbers. The program changes no grey value.

**Details**

![A warning about other grey values in the step Check](img/09/train-grey.png)

*The open scan has higher grey values than the scans that the classifier learned from.*

For each scan of a project, the program takes two levels from the grey values of the whole volume: the typical value of the darker part (the background, for example air) and of the brighter part (the material). It keeps them in the project when you open the scan or when **Run on all** counts it. It warns when one level moved by more than 10 % of the contrast between the two.

When the log file of the scanner gives the grey window of the reconstruction, the program compares it too. Two different windows always give a warning.

The warning shows:

- in the step **Check**, and in the line below its bar when the step is closed,
- in the step **Train** while it shows the 3D view,
- in the status bar, also when a count starts,
- in the window **Run on all scans** and in its list after the run,
- in the column [Grey values](#scans.grey) of the table **All scans**.

When it warns, check that the scans were reconstructed with the same settings. When the settings differ, reconstruct them again. A count on a scan with another grey scale can be wrong.

NOTE: A warning is not proof. A specimen with denser material also moves the material level.

<a id="predict"></a>
## Show the prediction in 3D

**In short:** The classifier can give a class to each voxel of the whole scan. Click **Show in 3D** in the step **2 Train**. The 3D view then shows the classes in their colours. You can export the classes and a mask of each class.

**Details**

![The step Train with the 3D view: the classes of the prediction in their colours](img/09/predict-3d.png)

*The built-in phantom, cut in half by the clip box. The classes of the prediction are in their colours. A box at the top left of the picture names them.*

You need a classifier that is trained in this session, or a saved classifier of the project. You do not need a project. You do not need to save the classifier.

1. Train a classifier. See [Step 2, Train](#train).
2. Click **Show in 3D**. The program starts the prediction when there is none of this classifier.
3. Look at the picture. It fills with the class colours, from the front. A progress bar shows. You can use the program during the work.
4. Wait until the box at the top left of the picture shows **Colours: prediction**.
5. Clear the check box of a class to hide its colour.
   To see objects inside other material, turn on **Show only the checked classes** and clear the check box of the outer class.
6. Change the clip box on the **3D view** tab, or carve the volume, to look inside. The colours are cut away with the data.
7. Click **Back to the slices** to paint again.

The program starts this work only when you click.

**While the picture fills.** The box at the top left of the picture shows how much is done, for example **Prediction: 37 % of the scan**. A voxel without a class colour can be a voxel that has no class yet. Each class that you see is final. The program does not show a coarse preview, because the features depend on the size of the voxels: a preview would show other classes.

The parts inside the clip box come first, and of these the parts near the middle of the picture. When you turn the volume or change the clip box, the order follows.

![The 3D view while the prediction fills the picture](img/09/predict-filling.png)

*The box at the top left shows how much of the scan has a class.*

**A part of the scan.** Make the clip box smaller to look at one part of the scan. Then keep **Only inside the clip box** selected. The program classifies only the voxels in the box. This takes less time. A line shows which box has classes. All other voxels have no class. If you make the clip box larger later, make the prediction again.

![The same phantom with Show only the checked classes: three objects in the colour of their class](img/09/predict-only.png)

*The same prediction with **Show only the checked classes** and only the class **Particle** checked.*

| Control or line | Function |
|---|---|
| <a id="predict.clip"></a>**Only inside the clip box** | Classifies only the voxels in the clip box. It is selected at the start. It is grey while the clip box has the size of the scan: the program then classifies the whole scan. |
| <a id="predict.run"></a>**Show prediction in 3D** | Shows after **Show in 3D** when there is no prediction yet. Classifies the loaded scan, or the part in the clip box, and shows the result. After the first time, the button is **Make the prediction again**. |
| <a id="predict.cancel"></a>**Cancel** | Stops the work. The voxels that have a class keep it. The step shows **Not complete** and how much is done. You cannot export this result. |
| <a id="predict.part"></a>**Only the box ...** or **Not complete** | Shows which part of the scan has classes. This line is not there when the whole scan has classes. |
| <a id="predict.state"></a>**Current** or **Not current** | **Not current** shows when the classifier or the mask changed after the prediction was made. Make the prediction again. |
| <a id="predict.layer"></a>**Colours in 3D** | Selects the colours of the picture: **Prediction**, **Objects** (picked or counted objects) or **None**. |
| <a id="predict.class"></a>Check box of a class | Shows or hides the colour of the class. |
| <a id="predict.only"></a>**Show only the checked classes** | Leaves out all voxels that are not in a checked class. Use it to see objects inside other material. |
| <a id="predict.opacity"></a>**Opacity** | How strongly the colours cover the volume. |
| <a id="predict.export"></a>**Export prediction...** | Opens the window [Export the prediction](#predict.export.start). |

The colours are those of the classes in the step **Train**. A class with "background" or the word "air" in its name is not checked at the start. A class that is not checked has no colour. Its voxels still show as the transfer function gives them. **Show only the checked classes** removes these voxels from the picture.

In the modes MIP, minimum and average, the first coloured class on each line of sight gives the colour. Clear the check box of an outer class to see the colour of an inner class.

<a id="predict.reduced"></a>
**Graphics memory for the colours.** The 3D view keeps the scan in memory. It also uses one byte per displayed voxel for the classes. For a mask alone, one byte stores up to eight voxels.

RVox limits the memory for the mask and for a prediction with a mask. This leaves room for calculations. If necessary, RVox uses a lower resolution for the colours. A line in the step and the status line say so. The mask and the saved classes keep their original resolution.

**How RVox selects a colour.** A block of voxels takes one colour. When the block holds several classes, the class of [Count the class](#count.class) wins, then the other classes, then the specimen, then the background. So small objects do not vanish, but they can look a little larger. The slices, the counts, the measurements and the exports keep the full resolution. The same applies to the colours of counted and picked objects. There, the selected object wins, then a clump, a picked, a found and a rejected object.

The picture has room for one set of colours. The newest action decides: a new prediction shows the prediction, and a pick or a count shows the objects. The box at the top left of the picture says which colours you see.

The program classifies again only when you click. A scan that you open removes the prediction. When you close the program, the prediction is gone. Export it if you want to keep it.

The work runs on the graphics card. When the computer has more than one graphics card of the same model, the program uses all of them. The line below **Current** then shows, for example, **made in 9.0 s on 2 graphics cards**. Cards of different models can round numbers differently, so the program does not mix them. Without a usable graphics card the processor does the work, which takes much longer.

**With a mask.** When [Only inside the mask](#train.inside) is on, RVox skips empty tiles. A tile is a box of voxels. RVox makes the other boxes smaller where possible. It can split a box when this saves work.

When the prediction ends, compare **Mask kept** with **Tiles covered**. Both numbers refer to the part of the scan that you selected. For example, the mask can keep 3 % of the voxels while the boxes cover 20 %. A box can include gaps between objects. Filters also read nearby grey values outside the boxes. The figures do not include this extra work.

If a tile needs too much graphics memory, RVox tries again with less work at a time. It can divide the tile into smaller boxes. A small mask does not free the memory of the loaded scan. The 3D colours also need memory. To limit the prediction to one area, use **Only inside the clip box**.

NOTE: [Count from the classifier result](#count) always classifies the whole scan again, or all of the mask when there is one. It does not use a prediction of a part.

NOTE: The prediction has the resolution of the loaded volume. With a decimation above 1, it is coarser than the scan.

<a id="predict.export.start"></a>
### Export the prediction

**In short:** **Export prediction...** writes a class map and one mask for each class. The files have the size of the loaded volume.

**Details**

1. In the step **2 Train**, click **Show in 3D**, then click **Export prediction...**.
2. Select **Class map**, **Masks** or both.
3. Select the **Format**.
4. Read the size of the files.
5. Click **Choose folder and export...** and select a folder. The program makes a new folder **prediction** in it.

![The window Export prediction](img/09/predict-export.png)

*The export window.*

| Control | Function |
|---|---|
| <a id="predict.export.map"></a>**Class map** | One volume. Each voxel holds the number of its class: 1 for the first class, 2 for the second class. These are the number keys of the classes. |
| <a id="predict.export.masks"></a>**Masks** | One volume for each class. A voxel is 255 when it has the class, else 0. |
| <a id="predict.export.format"></a>**Format** | **TIFF slices**: one 8-bit file for each XY slice. **NRRD files**: one file for each volume. |
| <a id="predict.export.close"></a>**Close** | Closes the window. No file is written. |
| <a id="predict.export.cancel"></a>**Cancel** | In the step **Train**, during an export. Stops the export and deletes its unfinished folder. |

With **TIFF slices**, the folder holds these files. The slices have the numbers of the program, from 0.

```text
prediction/
  class-map/slice_0000.tif, slice_0001.tif, ...
  masks/1_Particle/slice_0000.tif, ...
  masks/2_Specimen/slice_0000.tif, ...
  prediction-info.json
```

With **NRRD files**, the folder holds `class-map.nrrd`, `mask-1_Particle.nrrd` and so on. A sign that a file name cannot have becomes `_`.

The file `prediction-info.json` holds the number, name and colour of each class, the size, the voxel size, the decimation, the classifier, and whether the prediction was current. It holds no folder name and no user name.

When you classified only the clip box, the files still have the size of the volume. Outside the box, each voxel is 0 in the class map and in each mask. In the class map, 0 means "not classified". The info file has the box (`classified_box`) and says that the scan is not complete (`whole_scan_classified`). You cannot export a prediction that you stopped with **Cancel**.

The program writes the info file last. While the export runs, the folder has the file `EXPORT-NOT-COMPLETE.txt`. A folder with that file is not complete. An export does not write into an older folder: the next one is **prediction-2**.

NOTE: The files are not compressed. A large scan needs much space. The program checks the free space before it starts.

NOTE: The program does not export class probabilities.

<a id="count"></a>
## Step 4, Count

**In short:** The step **4 Count** counts the particles of the open scan. Count them from the classifier result, or pick them with the mouse in the 3D view.

**Details**

![The step Count with three picked objects in the 3D view](img/09/count.png)

*The built-in phantom in **Isosurface** mode: three objects are picked (amber).*

There are two ways to count:

- **Classifier**: the program gives a class to each voxel of the scan and makes objects of one class. You [choose the class](#count.class). This needs a trained classifier.
- **By hand**: pick some particles, then let the program find the others. This needs no classifier and no project.

<a id="count.pick"></a>
### Pick by hand

**In short:** Click **By hand** in the step **Count**. Pick particles in the 3D view with the wand or the spray. Then **Find all like these** finds more.

1. On the **3D view** tab, set **Mode** in the **Render** section so that you see the particles. Then go back to the **Analysis** tab. **Isosurface** works well. See [Mode](02-3d-view.md#render.mode).
2. Click **Wand** and click a few particles. Or click **Spray** and drag over many particles.
3. Click **Find all like these**.
4. Click **Erase** and click the objects that are wrong.

| Control | Function |
|---|---|
| <a id="count.pick.orbit"></a>**Orbit** | No tool is on: the left button turns the view. `Esc` does the same. |
| <a id="count.pick.wand"></a>**Wand** | A click picks one particle. It starts at the brightest voxel behind the surface that you click. |
| <a id="count.pick.spray"></a>**Spray** | A drag picks all particles under the brush. |
| <a id="count.pick.erase"></a>**Erase** | A click takes a picked or found object away. |
| <a id="count.pick.brush"></a>**brush width** | The width of the spray brush in micrometres. |
| <a id="count.pick.tolerance"></a>**tolerance** | How far a grey value can be from the clicked one and still join. |
| <a id="count.pick.visible"></a>**Pick and find only what I can see** | The wand, the spray and **Find all like these** use only what the clip box, the cutting plane and the opacity show. It is on at the start. |
| <a id="count.pick.split"></a>**Split touching particles** | Cuts objects apart where they touch. |
| <a id="count.pick.brighter"></a>**Brighter voxels join** | Voxels brighter than the clicked one join, however bright they are. |
| <a id="count.pick.find"></a>**Find all like these** | Searches for objects like the picked ones. It looks only at what you can see, see below. |
| <a id="count.pick.undo"></a>**Undo** | Takes back the last click, stroke, search or erase. |
| <a id="count.pick.clear"></a>**Clear** | Removes all picked and found objects. The program asks first. |
| <a id="count.pick.cancel"></a>**Cancel** | Stops a search. |

While a pick tool is on, hold `Space` and drag to turn the view (`Alt` + left drag does the same). The right and middle buttons move it. `Shift` still carves and `L` still moves the light.

**Where the search looks.** With **Pick and find only what I can see** on, **Find all like these** takes an object only when its centre is visible: inside the clip box, in front of the cutting plane, and shown by the transfer function. An object that is taken is taken whole, also when a part of it is clipped. Turn the option off to search the whole scan. The status line says how many objects the program found and where it looked.

![The status line after Find all like these with a clip box, and the 3D view with the found objects in the clipped part only](img/09/count-find-clip.png)

*The volume is clipped. The program found objects only in the part that is visible.*

<a id="count.result"></a>
### The count

**In short:** The large number is the number of particles. The lines below it say where the number comes from.

![The step Count with the size histogram and the tools under By hand](img/09/count-panel.png)

*The step **Count** after a search of the whole scan, with **By hand** open. The program found 4 more objects, which this view does not show. The shape rules reject them, so the count stays 3.*

| Control or line | Function |
|---|---|
| <a id="count.total"></a>Large number | The particles. A clump counts as its estimated number. |
| <a id="count.lines"></a>**Picked by you**, **Found by the program**, **In n clumps**, **Rejected**, **To review** | Where the number comes from. |
| <a id="count.histogram"></a>Histogram | The diameter of each object. The bright bars are in the limits for one particle. Drag the two white lines to set the limits. |
| <a id="count.limit.min"></a>**One particle:** first field | The smallest diameter of one particle. Smaller objects are debris and do not count. |
| <a id="count.limit.max"></a>**One particle:** second field | The largest diameter of one particle. Larger objects are clumps. An object below this limit can be a clump too: see [How the program classes an object](#count.classes). |
| <a id="count.tiling"></a>Block line (under **Advanced**) | The classifier count works in blocks. The line says how many objects are near block borders or are very large. Nothing is counted twice. |
| <a id="count.from-classifier"></a>**Count from the classifier result** | Counts the whole scan. There are two steps: a class for each voxel, then the objects. See [Which classifier counts](#count.which). |
| <a id="count.mask"></a>Mask line | Says that the count from the classifier goes only inside the [mask](#mask.use). It also says when the project has a mask rule and this scan has no mask yet. |
| <a id="count.class"></a>**Count the class** | The class whose voxels are the objects. See [The class that is counted](#count.class-choice). |
| <a id="count.cancel"></a>**Cancel** | Stops the count. |
| <a id="count.save"></a>**Save result** | Stores the objects and the count in the project. It needs a project scan. The button is grey when the count cannot be stored, and a line says why. |
| <a id="count.export"></a>**Export table...** | Writes the object table as a CSV file. The last columns hold the limits of the count. |
| <a id="count.export.volume"></a>**Export object volume...** (under **Advanced**) | Writes a volume with the id of the object in each voxel. See [Export the object volume](#count.objects-volume). |
| <a id="count.method"></a>Method line | Says if the table comes from picks, from a classifier version or from the mask, and names the rule of the mask. |
| <a id="count.legend"></a>Colours | Amber: picked. Pale blue: found. Violet: clump. Grey: rejected. White: selected. Another [palette](07-menus-and-tools.md#menu.view.palette) has other colours. The legend shows them. |

**Version note.** In the development version after RVox 0.4.0, object table CSV exports must go outside the project folder. RVox replaces an existing CSV only after it finishes writing the new one. Count labels are prepared separately from the saved result. Cancellation or a save failure leaves the previous saved result available. A successful save replaces the result as before. **Save result** saves the table on screen and keeps changes to the other table in the draft.

CAUTION: Only **Save result** makes a count a result. Compare uses results only. After a decision in the review, click **Save result** again. Without a project, the program does not keep a count at all.

<a id="count.class-choice"></a>
#### The class that is counted

**In short:** **Count the class** says which class holds the objects. Look at it before you count.

The list shows the classes of the classifier that counts. At the start it shows the class **Particle**. Without a class of that name, it shows a class with "particle", "grain" or "object" in its name, else the second class. Choose another class when your objects are in that class.

The program keeps the choice for the classifier, with all its versions. In a project, the choice is in the project. **Run on all** uses it. A saved result records the name of the class. The table **All scans** and [Where the numbers come from](#compare.sources) show it.

- When the class is renamed or removed in a newer version, a warning says so. The program counts nothing until you choose a class.
- After you choose another class, the stored results of the other class show as older. Count those scans again.
- Without a project, the size limits that the program took from the objects of the other class do not fit. The next count takes new limits. Limits that you set stay.

<a id="count.draft"></a>
### Autosave and drafts

**In short:** While you work on a scan of a project, the program keeps your count in the project as a draft. Closing the program or a crash does not lose it. A draft is not a result.

**Details**

![The step Count with the line about the draft and the button Discard draft, and the table All scans with the word draft in the Count column](img/09/count-draft.png)

*Left: the step **Count** of a scan with a draft, with **Advanced** open. Right: the table **All scans** marks the scan.*

The program writes the draft after each step: a pick, a search, a decision in the review, a changed limit, a finished count. A draft holds the picked objects, the decisions and the mark **I checked this count**. When you open the scan again, the draft comes back. **Undo** cannot take back the steps from before.

| Control or line | Function |
|---|---|
| Line **Draft, not saved** (under **Advanced**) | Says that the count is kept but is not a result. It gives the count of the saved result, when there is one. |
| <a id="count.draft.discard"></a>**Discard draft** | Removes the draft after a question. The saved result of the scan shows again. |
| <a id="count.draft.load"></a>**Load draft** | Shows when objects are on the screen and the scan has a draft too. It drops those objects and shows the draft. This line is at the top of the step, because your new work is not kept until you decide. |

**Save result** stores the count. When the draft has no unsaved changes left, RVox removes it. **Compare**, **Run on all** and the marks of the scan never use a draft as a result.

- A draft belongs to the scan as it was loaded. When you load the scan with another decimation, the draft is kept and not shown. New work on that load is then not kept.
- In a [read-only](#project.lock) project the program writes no draft. It can show one that is there.
- A count of a classifier that you did not save is kept too. You can export its table. To store it, count again with a saved classifier.
- The limits that you set are kept for the whole project, not for each scan.

<a id="count.which"></a>
**Which classifier counts.** The count uses the classifier of this session: the one that you trained in the step **Train**, also when it is not saved. Without one, it uses the classifier in use from the project. The line under the button says which one counts.

![The step Count after a count with a classifier that is not saved: a line names the classifier, Save result is grey and a line says why](img/09/count-unsaved.png)

*A count without a project. **Save result** is grey, and the line below says why.*

| Situation | What you can do with the count |
|---|---|
| Project scan and saved classifier | **Save result** and **Export table...**. |
| Project scan, classifier not saved | **Export table...**. Save the classifier, then **Save result** stores this count. |
| No project | **Export table...**. The count stays until you close the program or open another dataset. |

<a id="count.classes"></a>
**How the program classes an object.** The size limits come from the smallest object of the project: 0.7 to 1.25 times its diameter. Without a project, they come from the middle size of the picked objects. You can change them. The [shape limits](#count.shape) start at a sphericity of 0.6 and an elongation of 2.5.

| Class | The object | Counts as |
|---|---|---|
| particle | is in the size limits and round enough | 1 |
| clump | is too large for one particle: its diameter is above the second limit, or its volume is more than 1.6 times the volume of one particle | its volume divided by the volume of one particle, rounded, at least 2 |
| elongated | is long and thin | 0 |
| debris | is too small, or not round enough | 0 |

The volume of one particle is the middle value of the volumes of the single particles. Example: one particle has 2500 µm³. A clump of 6900 µm³ counts as 3.

An object below the second size limit is a clump when its volume is above 1.6 times the volume of one particle. In the example, that is above 4000 µm³. A larger second limit does not change this.

<a id="count.clump-rule"></a>
**Clump rule.** The switch **Clump rule** under **Advanced** turns the rule about 1.6 times the volume off. Then only the second size limit makes a clump. The rule is on at the start. The project keeps your choice, and the origin of the numbers says when the rule is off.

An object that you pick counts as a particle, or as a clump when it is one.

<a id="count.shape"></a>
### Shape limits

**In short:** Two limits on the shape decide which objects are not a single particle. Click **Advanced** in the step **Count**, then **Shape limits**, to see them and to change them.

**Details**

![The Shape limits in the step Count: a histogram of sphericity and one of elongation, each with a white limit line](img/09/count-shape.png)

*The two shape limits. Bright bars are inside the limit. Grey bars are objects that the limit takes out.*

The heading shows both limits also when the part is closed, because they always act.

| Control | Function |
|---|---|
| <a id="count.shape.sphericity.plot"></a>Sphericity histogram | One bar for each range of sphericity. Drag the white line to set the limit. |
| <a id="count.shape.sphericity"></a>**sphericity at least** | An object of particle size with a lower sphericity counts as debris. 0 turns the limit off. |
| <a id="count.shape.elongation.plot"></a>Elongation histogram | One bar for each range of elongation. The axis ends at 8 or less; the last bar also holds longer objects. Drag the white line to set the limit. |
| <a id="count.shape.elongation"></a>**elongation at most** | An object with a higher elongation is long and thin. It does not count. |
| <a id="count.shape.reset"></a>**Use the start values** | Sets 0.6 and 2.5 again. |

**Sphericity** compares the surface of an object with the surface of a ball of the same volume. A ball has 1. The program finds the surface from the faces of the voxels. This estimate is rough. Box shapes get too high a value: a rod of 3 x 3 x 30 voxels gets 0.80. Small objects of a few voxels also get uncertain values. Thus do not use this limit to tell boxes or rods from balls.

**Elongation** is the longest axis of an object divided by its shortest axis. A ball has 1. Long, thin objects such as fibres have large values, so this limit finds rods.

The number after each field says how many objects that limit takes out. That number is exact. The colour of a bar follows the middle of its range.

The limits act on the objects that the program found. An object that you picked stays a particle or a clump. An object that you accepted or rejected keeps your decision.

The limits are stored with the result. They show in **Where the numbers come from** in the step **Compare**, and in each exported table. An exported object table has one column for each limit.

<a id="count.surface"></a>
### Surface rule

**In short:** The surface rule counts only the objects near the specimen, for example to leave out debris of the mount. It can also do the opposite. It needs a classifier with a class for the specimen.

**Details**

![The 3D view with the objects of a classifier count: objects that the surface rule leaves out are red, and the Surface rule in the step Count is open](img/09/count-surface.png)

*The rule **Only objects near the specimen**. The object that floats away from the specimen is red: it does not count.*

1. Train a classifier with a class that has "specimen" in its name. Paint the surface of the specimen too.
2. In the step **Count**, click **Advanced**, then **Surface rule**.
3. Select **Only objects near the specimen** or **Only objects away from the specimen**.
4. Set the **distance**.
5. Click **Count from the classifier result**. When a count is on the screen already, the program makes its objects again at once.

| Control | Function |
|---|---|
| <a id="count.surface.mode"></a>**All objects** / **Only objects near the specimen** / **Only objects away from the specimen** | Selects the objects that count. **All objects** turns the rule off. |
| <a id="count.surface.distance"></a>**distance** | The distance in micrometres. The start value is the diameter of one particle. |

**What the distance means.** It is measured from the centre of a voxel of the specimen class to the centre of the nearest voxel of an object. An object is near when one of its voxels is within the distance. An object that touches the specimen, or lies inside it, is near. A distance below one voxel finds no object near.

The specimen is what the classifier calls the specimen class. When the classifier gives that class to the mount too, the rule keeps the debris on the mount. Look at the prediction first.

The objects that the rule leaves out are not in the object table and not in the count. In the 3D view and on the slice images they are red. The rule is stored with the result. It shows in **Where the numbers come from** and in the exported tables.

The rule does not act on picked objects. It needs the classes of a count from the classifier. A stored result does not keep the objects that it left out. Count again to see them.

A count keeps the rule that made it. When you open a stored result that was made with another rule, a line says so, and **Save result** and the exports name the rule of the result. Count again to apply the rule that is set now.

When the program makes the objects again, it keeps your review decisions for the objects that stay the same.

<a id="count.objects-volume"></a>
### Export the object volume

**In short:** **Export object volume...** writes a volume in which each voxel holds the id of its object, and 0 where there is no object. A table gives the measurements of each id. Use it to show or measure the objects in another program.

**Details**

![The window Export object volume](img/09/count-export-volume.png)

*The window says the size of the files and their bits.*

1. Count or pick the objects.
2. In the step **Count**, click **Advanced**, then **Export object volume...**.
3. Select the **Format**.
4. Read the size of the files.
5. Click **Choose folder and export...** and select a folder. The program makes a new folder **objects-volume** in it.

| Control | Function |
|---|---|
| <a id="count.export.volume.format"></a>**Format** | **TIFF slices**: one file for each XY slice. **NRRD file**: one file for the volume. |
| <a id="count.export.volume.start"></a>**Choose folder and export...** | Asks for the folder and writes the files. |
| <a id="count.export.volume.close"></a>**Close** | Closes the window. No file is written. |
| <a id="count.export.volume.cancel"></a>**Cancel** | In the step **Count**, during an export. Stops it and deletes its unfinished folder. |

```text
objects-volume/
  id-map/slice_0000.tif, slice_0001.tif, ...   (or id-map.nrrd)
  objects.csv
  objects-info.json
```

The voxels have 16 bits when the largest id is 65535 or less, else 32 bits. The window and the info file say which. The column **id** of `objects.csv` is the value in the volume. Rejected objects, debris and long, thin objects have their voxels too: the columns **class** and **state** say what counts. Objects that the [surface rule](#count.surface) leaves out are not in the table and not in the volume.

The files have the size of the loaded volume. With a decimation above 1, they are coarser than the scan. The info file holds the size, the voxel size, the decimation, what made the count and the limits. It holds no folder name and no user name.

The voxels of a classifier count are made again from the classes of the count, so the export takes about as long as the object step of a count. A stored picked result keeps no voxels: pick the objects again to export them. The program writes the info file last. A folder with the file `EXPORT-NOT-COMPLETE.txt` is not complete.

<a id="count.review"></a>
## Step 5, Review

**In short:** The review queue holds the objects that the program is not sure about: clumps and objects near a limit. Decide about each one.

![The step Review with the queue and the table of all objects](img/09/review.png)

*The step **Review**. The table lists all objects of the count.*

1. Click an object in the queue. The views move to it.
2. Press `A` to accept it, or `R` to reject it.
3. For a wrong number, click **It is one** or **It is N**.
4. Click **Save result**.

| Control | Function |
|---|---|
| <a id="count.review.method"></a>**Show method** | Opens a read-only summary of the saved result for the open project scan. It is available when that scan has a saved result. |
| <a id="count.review.row"></a>Row of the queue | Number, class, diameter and confidence (0 to 1). The least certain object is first. |
| <a id="count.review.accept"></a>**Accept (A)** | The class and the count are right. |
| <a id="count.review.reject"></a>**Reject (R)** | The object does not count. |
| <a id="count.review.one"></a>**It is one** | The object is one particle. |
| <a id="count.review.n"></a>**It is N** | The object is a clump of N particles. Set N in the field. |
| <a id="count.review.checked"></a>**I checked this count** | Shows when no object waits and you decided about no object. Select it when you looked at the count and it is right. |
| <a id="count.table.row"></a>**id** (table **All objects**) | Shows the object in the 3D view and on the slice images. |
| <a id="count.table.sort"></a>Column header | Sorts the table. A second click turns the order. |

**Version note.** **Show method** is in the development version after RVox 0.4.0. It opens **Saved result method** and shows the recorded source, count method and saved review state. The dialog describes the saved result even when unsaved work or a draft is visible. The live Review table can reflect current limits while the dialog reports saved settings. Click **Save result** to keep review changes.

The dialog says **Unknown** where the saved record does not establish a value. Current archives do not establish the loaded grid, spacing, step or crop. The recorded source voxel size can be a placeholder, so its calibration status is also **Unknown**. Automatic threshold values can be unavailable. Check these details from your records before using the summary as a method description.

A count is **reviewed** when no object waits and you decided about at least one object, or you selected **I checked this count**. A picked object counts as decided.

NOTE: The mark **I checked this count** goes away when you change the size limits or add or remove objects, because the count is then another one. Click **Save result** to keep the mark.

<a id="compare.step"></a>
<a id="compare"></a>
## Step 6, Compare

**In short:** The step **6 Compare** shows one dot for each specimen, the middle value of each group, and a test.

**Details**

![The step Compare: dot plot, test, pair table and the side panel](img/09/compare.png)

*Particles per specimen in three groups. The hollow dot comes from an older result. Two scans of group C have no result.*

Each scan is one specimen and gives one value. Two scans of the same specimen are not two specimens.

| Control | Function |
|---|---|
| <a id="compare.measure"></a>**Measure** | The number that is compared. See the table below. |
| <a id="compare.group-by"></a>**Group by** | The factor whose groups the plot and the test use. |
| <a id="compare.source"></a>**Counts** | Which counts take part. See [Picked and classifier counts](#compare.mixed). |
| <a id="compare.reviewed"></a>**Only reviewed counts** | Leaves out the scans whose count you did not review. |
| <a id="compare.current"></a>**Only current results** | Leaves out the results of an older classifier or other rules. |
| <a id="compare.export"></a>**Export table...** | Writes the values, the group numbers, the test and the origin of the numbers as a CSV file. |
| <a id="compare.stale"></a>Warning | Some values are older. Count those scans again before you compare. |
| <a id="compare.plot"></a>Dot plot | One dot for each specimen. The line is the middle value (median) of the group. A click on a dot opens the scan. |
| <a id="compare.legend"></a>Legend | Filled dot: current result. Hollow dot: older result. Diamond: picked by hand. |
| <a id="compare.sources"></a>**Where the numbers come from** (under **Advanced**) | The kind of count, the classifier, the counted class, the rules, the filters and the scans. Each exported table holds these lines. |

The choices are above the plot and in the side panel.

**Version note.** In the development version after RVox 0.4.0, comparison CSV exports must go outside the project folder. RVox replaces an existing CSV only after it finishes writing the new one.

<a id="compare.drafts"></a>
**Drafts.** When a scan has a [draft](#count.draft), a warning above the plot says how many scans have one. The plot and the test use saved results only. An exported table says the same.

| Measure | Meaning |
|---|---|
| Particles per specimen | The count of each scan. |
| Particles per mm² of surface | The count divided by the surface area of the specimen. It needs a classifier with a specimen class. |
| Mean particle diameter (µm) | The mean diameter of the single particles. |
| Share of particles in clumps | 0 to 1. |
| Surface area (mm²) | The surface of the specimen. It needs a classifier with a specimen class. |

<a id="compare.mixed"></a>
### Picked and classifier counts

**In short:** A count that you picked by hand and a count of a classifier are two different measurements. RVox mixes them only when you choose it, and then marks each value.

**Details**

![The step Compare in the mixed choice: a warning above the plot and diamonds for picked counts](img/09/compare-mixed.png)

*Two scans of group C have a picked count. Their dots are diamonds, and a warning is above the plot.*

| Choice in **Counts** | Which scans have a value |
|---|---|
| **Classifier results only** | Scans with a result of the classifier in use. Without a classifier in use: of any classifier. |
| **Picked results only** | Scans with a saved picked count. |
| **Results from the mask only** | Scans with a saved count of the [objects of a mask](#mask.count). |
| **Classifier, else picked (mixed)** | The classifier result. For a scan without one, the picked count. |

RVox starts with **Classifier results only** when a classifier is in use or a classifier result is stored. Else it starts with the kind of the newest result: **Results from the mask only** or **Picked results only**. The list **Scans without a value** names each scan that is left out, and why.

In the mixed choice:

- A picked value has a diamond in the plot, and a circle stays a classifier value.
- The column **Result** of the table says **picked by hand** or the classifier version.
- A warning gives the number of values of each kind.
- **Where the numbers come from** and the exported table name the scans with a picked count. The column `counted_by` says for each value how it was made.

A classifier result that the filters leave out is not replaced by the picked count of the scan.

CAUTION: In the mixed choice the test uses both kinds of value as one. A difference between the groups can then come from the way of counting. Count all scans the same way before you report a result.

<a id="compare.test"></a>
### The test

**In short:** The test asks how often groups that do not differ would give a difference as large as yours. The answer is the p-value.

The program uses a rank test. It looks at the order of the values, not at their size.

| Groups with values | Test |
|---|---|
| 2 | Mann-Whitney U |
| 3 or more | Kruskal-Wallis |

The lines show the test, its statistic (U or H), the p-value, an effect size and notes. Read the notes. They say what the result can and cannot show.

**Exact and approximate p-values.** For small groups the program counts each way of dealing the specimens into the groups. Then the p-value is **exact**. For more than 2 million ways, it uses a formula that is close. Then the p-value is **approximate**, and the notes say so. With two groups and no equal values, the value is exact also above that limit, when the product of the two group sizes is 400 or less (for example 20 and 20).

**Small groups limit the p-value.** Six specimens go into two groups of 3 in 20 ways. The most extreme result and its mirror are 2 of the 20. So the smallest possible p-value is 2 / 20 = 0.1. Two groups of 3 can never give p below 0.05, however large the difference is. Two groups of 4 can give 2 / 70 = 0.029.

A large p-value does not show that the groups are the same. A p-value does not say how large a difference is. Look at the dots.

<a id="compare.pairs"></a>
### Pairs of groups

**In short:** With three groups or more, the table compares each pair of groups.

![The pair table and the list of the scans with their values](img/09/compare-table.png)

*The pair table and the scan table. The column **p (Holm)** is the p-value after the correction.*

The column **p (Holm)** corrects each p-value for the number of pairs. Use that column when you look at more than one pair. The column **kind** says if the p-value of the pair is exact or approximate.

| Control | Function |
|---|---|
| <a id="compare.scan"></a>Scan name (table **Scans**) | Opens the scan. |

<a id="limits-09"></a>
## Limits

- The scans of one project must have the same grey scale. The classifier uses the stored grey values. Reconstruct all scans of a project with the same settings. The program [warns](#train.grey) when they differ, but it does not correct them.
- [Proposed classes](#propose) follow the grey value and the texture only. Check each group before you use it.
- A mask is a threshold for the whole scan. It cannot follow grey values that change from one side of the scan to the other.
- There are no regions of a specimen. The column **Region** of the object table is empty.
- The shape limits use two simple measures. They cannot tell every shape apart.
- Touching particles are split only when they have enough voxels. At 7 voxels across, the split is not reliable.
- The sphericity of box shapes is too high. The elongation rule finds long, thin objects.
- A whole scan on the processor is very slow. Use a computer with a graphics card.
- A count of a scan loaded with a decimation above 1 is not reliable.
- The analysis tools were tested on Windows with graphics cards, on two reduced copies of real scans. They were not tested on 16-bit scans, on graphics cards of other makers or on integrated graphics. Speed and memory use on full-size scans are not measured.
- The count was tested on real scans only with bright objects that are easy to see. Check some counts by hand before you use the numbers.
- The file dialogs of the system were not tested for the analysis tools.

**See also**

- [Get started](01-get-started.md)
- [3D view](02-3d-view.md)
- [Slices](05-slice-view.md)
- [Menus and tools](07-menus-and-tools.md)
