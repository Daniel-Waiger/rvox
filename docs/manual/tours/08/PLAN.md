# Plan of the video tutorials

Thirteen videos. The scripts are in `scripts/`. The trial tours in `trial/` do the actions of the
scripts on the example data, without captions. They do not cover the title cards, the file windows of
Windows, and pure highlight scenes. `FINDINGS.md` says what was found on the way.

All 13 tutorials are recorded: 1 to 4 on `specimen_01` and `specimen_02`, 5 to 13 on regions with real
particles. No tutorial uses synthetic data.

## The set

| No. | Tutorial | Length | Data | Do first |
|---|---|---|---|---|
| 1 | [Look at a dataset](scripts/01-look-at-a-dataset.md) | 2:35 | `specimen_01` | none |
| 2 | [Measure a structure](scripts/02-measure-a-structure.md) | 2:32 | `specimen_01` | 1 |
| 3 | [Make a movie](scripts/03-make-a-movie.md) | 2:05 | `specimen_01` | 1 |
| 4 | [Light in the 3D view](scripts/04-light.md) | 1:56 | `specimen_02` | 1 |
| 5 | [Make an analysis project](scripts/05-analysis-project.md) | 3:03 | `specimen_03`, `specimen_04`, `specimen_05` | 1 |
| 6 | [Train a classifier](scripts/06-train-a-classifier.md) | 4:05 | project `particle_study`, scan `specimen_03` | 5 |
| 7 | [Check a classifier](scripts/07-check-a-classifier.md) | 4:23 | project `particle_study`, version 1 of Tutorial 6 | 6 |
| 8 | [The prediction in 3D](scripts/08-prediction-in-3d.md) | 3:23 | project `particle_study`, version 1 of Tutorial 6 | 6 |
| 9 | [Count with a classifier](scripts/09-count-with-a-classifier.md) | 3:56 | project `particle_study`, version 1 of Tutorial 6 | 6 |
| 10 | [Count all scans and review](scripts/10-review-a-count.md) | 3:42 | project `particle_study` after Tutorial 9, with `specimen_06` to `specimen_14` added | 9 |
| 11 | [Pick and count by hand](scripts/11-pick-by-hand.md) | 3:03 | `specimen_05` | 1 |
| 12 | [Compare groups](scripts/12-compare-groups.md) | 4:05 | project `particle_study` after Tutorial 10 (12 scans) | 9 and 10 |
| 13 | [Updates, sharing and speed](scripts/13-updates-sharing-speed.md) | 2:14 | project `particle_study` after Tutorial 12 | 5 |

Total: 41:03 minutes. The longest one has 4:23 minutes. The limit is 5 minutes. The lengths are
those of the videos in `docs/manual/video/`. A recording is longer than the sum of the scenes of
its script, because the pointer moves and the waits add time.

Tutorials 1 to 4 show the viewer. Tutorials 5 to 12 are one course about the analysis. Tutorial 13
stands alone. A person who has only a few bright objects can go from 1 to 11.

## Each tutorial

### 1. Look at a dataset

- For: A new user. No knowledge of the program.
- Afterwards the viewer can: open a scan, find a good view, hide the container, cut into the volume, and step through slices.
- Manual: `01-get-started.md`: loading. `02-3d-view.md#render.mode`, `#clip`. `03-transfer-function.md`. `05-slice-view.md`.

### 2. Measure a structure

- For: A user who needs sizes from slices.
- Afterwards the viewer can: measure a length, outline a structure on several slices, read its volume estimate and export the table.
- Manual: `06-measure.md`: Line, Magic wand, Smoothing, labels, export.

### 3. Make a movie

- For: A user who needs a movie for a talk or a page.
- Afterwards the viewer can: make a turntable and a movie with own keyframes, also with a moving cut and a moving light.
- Manual: `04-flight-recorder-and-export.md`.

### 4. Light in the 3D view

- For: A user who makes pictures.
- Afterwards the viewer can: set, move and fix the light, and know in which modes it works.
- Manual: `02-3d-view.md#render.lighting`, `#render.light.ball`, `#viewport.light`, `#render.light.space`, `#render.light.point`.

### 5. Make an analysis project

- For: A user who wants to analyse more than one scan.
- Afterwards the viewer can: decide from the voxel size if an object can be counted, plan the group sizes, and make a project.
- Manual: `09-analysis.md#project`, `#project.new.create`, `#resolution-check`, `#project.groups.sizes`.

### 6. Train a classifier

- For: A user who wants to tell particles from other bright structures.
- Afterwards the viewer can: add a class, paint, train with **Live update**, find and correct mistakes, and save a version.
- Manual: `09-analysis.md#train`, `#train.classifier`, `#train.class.add`, `#train.live`, `#train.save`.

### 7. Check a classifier

- For: A user who trained a classifier.
- Afterwards the viewer can: judge a classifier by eye, read the checks, and test it on data that it does not know.
- Manual: `09-analysis.md#train.overlay.wipe`, `#train.oob`, `#train.check`, `#train.grey`.

### 8. The prediction in 3D

- For: A user with a trained classifier.
- Afterwards the viewer can: show classes in 3D, find mistakes, limit the work to a box, and export a class map and masks.
- Manual: `09-analysis.md#predict`, `#predict.only`, `#predict.clip`, `#predict.state`, `#predict.export.start`; `02-3d-view.md#render.mode`.

### 9. Count with a classifier

- For: A user who counts particles, grains or other small objects.
- Afterwards the viewer can: count the objects of a scan, set the limits, find out what is missed, and check the count against a list of marked particles.
- Manual: `09-analysis.md#count`, `#count.from-classifier`, `#count.histogram`, `#count.shape`, `#count.draft`, `#count.save`.

### 10. Count all scans and review

- For: A user with a classifier and more than one scan.
- Afterwards the viewer can: count all scans of a project, decide about doubtful objects, and know what a review does not show.
- Manual: `09-analysis.md#run-on-all`, `#scans.add`, `#count.review`, `#count.review.one`, `#count.export`, `#count.objects-volume`.

### 11. Pick and count by hand

- For: A user with bright objects in one scan.
- Afterwards the viewer can: pick, find and count objects without a classifier, and know when this is enough.
- Manual: `09-analysis.md#count.pick`, `#count.pick.find`, `#count.limit.min`, `#count.review`; `02-3d-view.md#render.mode`.

### 12. Compare groups

- For: A user with counts of several scans.
- Afterwards the viewer can: group scans, see when a group is too small, read the plot, the test and the pair table, and export them.
- Manual: `09-analysis.md#project.groups`, `#project.groups.sizes`, `#compare`, `#compare.test`, `#compare.pairs`, `#compare.reviewed`, `#compare.sources`.

### 13. Updates, sharing and speed

- For: A user in a group, or the person who installs the program.
- Afterwards the viewer can: update and go back, open a project that is in use, and run the speed test.
- Manual: `07-menus-and-tools.md#update`, `#update-go-back`; `09-analysis.md#project.lock`.

## The example data

| Folder | What it is | Used in |
|---|---|---|
| `specimen_01`, `specimen_02` | Two real scans of one kind of specimen, as reduced copies: 712 x 712 x 439 voxels of 14.17 µm. | 1 to 4 |

**The 12 regions.** Voxels of 6.68 µm, full resolution.

| Folder | Group in tutorial 12 | What it shows | Voxels | mm³ | Used in |
|---|---|---|---|---|---|
| `specimen_03` | Hairy part | narrow hairy part 1 | 470 x 320 x 330 | 14.8 | 5 to 10, 12 |
| `specimen_04` | Hairy part | narrow hairy part 2 | 220 x 320 x 400 | 8.4 | 5, 7, 10, 12 |
| `specimen_05` | Thin sheet | sheet 1 | 540 x 420 x 310 | 21.0 | 5, 7, 10, 11, 12 |
| `specimen_06` | Hairy part | narrow hairy part 1, near its end | 380 x 340 x 320 | 12.3 | 10, 12 |
| `specimen_07` | Hairy part | narrow hairy part 2, near its end | 340 x 320 x 320 | 10.4 | 10, 12 |
| `specimen_08` | Hairy part | a wide hairy part, near its end | 370 x 340 x 330 | 12.4 | 10, 12 |
| `specimen_09` | Hairy part | the same wide part, further in | 430 x 400 x 300 | 15.4 | 10, 12 |
| `specimen_10` | Thin sheet | sheet 1, further out | 470 x 360 x 310 | 15.6 | 10, 12 |
| `specimen_11` | Thin sheet | sheet 2 | 420 x 420 x 320 | 16.8 | 10, 12 |
| `specimen_12` | Thin sheet | sheet 2, next to 11 | 420 x 420 x 320 | 16.8 | 10, 12 |
| `specimen_13` | Thin sheet | sheet 2, other edge, with more particles | 420 x 420 x 300 | 15.8 | 10, 12 |
| `specimen_14` | Thin sheet | sheet 2, further out | 380 x 400 x 340 | 15.4 | 10, 12 |

**What they are.** They are 12 regions cut out of ONE scan of ONE specimen. They do not overlap. They are not 12
specimens. Tutorial 5 says this on the screen for the first three, and the title card of tutorial 12 says it for all.

**They differ in size,** from 8 to 21 mm³. The program compares the count of each scan. It has no count for each mm³ of
the region. The measure **Particles per mm² of surface** needs a class for the specimen that covers its surface. On the thin
sheets this classifier gives most of the sheet the class Hair, so do not show this measure. The size does not explain
the difference between the groups: the sheets are the larger regions and hold fewer particles.

**What the particles are.** Small, bright, compact grains that sit on the hairs and on the thin sheet. Most
of the counted ones are 28 to 65 µm across, that is 4 to 10 voxels. The owner of the data confirmed this. The hairs, the
wall and the sheet are the specimen.

**The marked particles** (the count by eye of `FINDINGS.md`). `reference/` holds the place of each marked particle.

- How: a program listed all bright spots, with a low limit. Then each spot was looked at in three directions,
  and marked as clear, doubtful or no particle. The marked places were compared with projections of the region,
  to look for missed particles.
- Who: the AI agent that wrote these scripts, not a person. The videos say that a tool marked the particles. A person who knows
  the data must repeat it before the videos are published.
- It is NOT a known truth. `specimen_03` was looked at two times: 42 clear particles, then 53. All 42 were
  again in the 53. The scripts give both numbers.

| Region | Clear | Doubtful |
|---|---|---|
| `specimen_03` | 42 (second look: 53) | 30 |
| `specimen_04` | 29 | 22 |
| `specimen_05` | 36 | 59 |

The whole region was counted each time.

The regions 06 to 14 have no count by eye.

**The groups of tutorial 12.** The owner decided on 2026-12-28 to use real regions as groups. The aim is to show the
functions of the program, not to prove a result. The videos say so: a title card at the start, and the words "an example, not
a finding".

## Rules for the recording

1. Use a release build. A debug build was more than 20 times slower on the whole-scan prediction.
2. Window: 1600 x 900 in all videos. `text-scale 1.2`, 30 frames per second, quality 60.
3. Opening card: `title "<title>" sub="- line\n- line" dur=8`. The closing card is the same with `dur=7`.
4. A caption has at most two lines. Use `pos=top` when the control is in the lower quarter of the window.
5. The caption shows before the action, and stays for the seconds of the scene.
6. Use folders with neutral names for projects and exports, for example `D:/tutorial/particle_study`. The
   window for a new project, the section **Project** and the status bar after an export show the
   full folder. Close the section **Project** when it is not the topic.
7. Never show **Tools** > **Diagnostics...** or **Log...**: they show folders with the user name.
8. No species, no names of parts of the body, no words of one use case. Say particle, hair, specimen, wall,
   thin sheet. Class names: Particle, Specimen, Background, Hair.
9. The numbers in the captions come from the trial tours. Read them again in the recording. When a
   number differs, change the caption, not the picture.
10. Waits are not cut. **Find all like these** takes 2 to 3 seconds, a count about 1 second, a prediction of a whole
    region 0.2 seconds, **Run on all** for 11 regions 11 seconds. Two parts are left out with `record pause`: in tutorial
    12 the choices of the groups that repeat, and in tutorial 10 the steps that set the 3D view again.
11. The counts, the ids of the objects and the review queue follow from the strokes. Use exactly the strokes of the
    trial tours. The trials gave the same numbers in each run.

## Order of the work

`make.sh` records the tutorials in the order of their numbers. It keeps the project after tutorials 5, 6, 9, 10
and 12 in `OUT/projects`, so that each tutorial can be recorded again alone:

1. 6 starts from the project after 5.
2. 7, 8 and 9 start from the project after 6.
3. 10 starts from the project after 9, with `specimen_06` to `specimen_14` in `RVOX_ANALYSIS_ADD_SCAN`.
4. 12 starts from the project after 10, and 13 from the project after 12.
5. 11 needs no project.

For 13, `make.sh` first starts a program that holds the project open.

How to run a trial (the variables are in `docs/dev/tour-scripting.md`):

```text
export RVOX_NO_UPDATE=1
export RVOX_TUTORIAL_DATA=<folder of the example data>
export RVOX_TOUR_WORK=<empty folder>
D=$RVOX_TUTORIAL_DATA
export RVOX_ANALYSIS_ADD_SCAN="$D/specimen_03;$D/specimen_04;$D/specimen_05"
rvox --tour docs/manual/tours/08/trial/05.tour --tour-out <out>/05   # makes particle_study.rvoxproj
unset RVOX_ANALYSIS_ADD_SCAN
export RVOX_ANALYSIS_PROJECT=$RVOX_TOUR_WORK/particle_study.rvoxproj
rvox --tour docs/manual/tours/08/trial/06.tour --tour-out <out>/06   # copy the project after it
```

Run 07, 08 and 09 each on a copy of the project after 06. Run 10 on the project after 09, with the 9 new regions in
`RVOX_ANALYSIS_ADD_SCAN`. Run 12 on the project after 10, and 13 on the project after 12. 08 needs
`RVOX_PREDICTION_EXPORT`, 10 and 11 need `RVOX_OBJECTS_EXPORT`: each an empty folder that exists.
