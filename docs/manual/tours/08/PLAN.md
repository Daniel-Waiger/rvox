# Plan of the video tutorials (RVox 0.4.0)

Eighteen videos. All are recorded again for the layout with three tabs. The scripts are in `scripts/`, one recording tour
for each is beside this file. `RECORDING.md` says how to record again. `make.sh` records.

**State on 2026-12-30: recorded.** The videos are in `docs/manual/video`, the pictures in `docs/manual/img/08`, and the
written chapter is `docs/manual/08-tutorials.md`. The full-quality recordings are kept outside the repository.

`trial/` holds the trial tours of 0.3.0. They use the old layout and do not run now. `FINDINGS.md` is the record of the
trials of 0.3.0.

## The set

| No. | Tutorial | Length | Old no. | Data | State at the start | Teaches |
|---|---|---|---|---|---|---|
| 1 | [Look at a dataset](scripts/01-look-at-a-dataset.md) | 2:45 | 1 | `specimen_01` | none (the program has just started) | Open a scan, find a view, cut into it and step through slices. |
| 2 | [Find your way](scripts/02-find-your-way.md) | 2:45 | new | `specimen_01` | the specimen open on the **3D view** tab | Tool rules, the status chip, Advanced folds, palettes, the run log and Save a report. |
| 3 | [Measure a structure](scripts/03-measure-a-structure.md) | 2:35 | 2 | `specimen_01` | the specimen open on the **Slices** tab | Length, magic wand, labels, the volume estimate and the export of tables. |
| 4 | [Cut out a part of a scan](scripts/04-cut-a-part.md) | 3:15 | new | `specimen_01` | the specimen open on the **3D view** tab | Crop region: box, cylinder and outline, and saving a part as its own scan. |
| 5 | [Make a movie](scripts/05-make-a-movie.md) | 2:10 | 3 | `specimen_02` | the second specimen in grey, with window and less ambient light | A turntable, own keyframes with a cut and a light, and the export. |
| 6 | [Light in the 3D view](scripts/06-light.md) | 2:00 | 4 | `specimen_02` | the second specimen open on the **3D view** tab | Set, move and fix the light, and know the modes in which it works. |
| 7 | [Make an analysis project](scripts/07-analysis-project.md) | 3:10 | 5 | `specimen_03`, `specimen_04`, `specimen_05` | no project; the three scans are in `RVOX_ANALYSIS_ADD_SCAN` | The start page, when a project is needed, the voxel-size check and group sizes. |
| 8 | [Mask: threshold and count](scripts/08-mask-and-count.md) | 3:45 | new | project `particle_study`, `specimen_05` | a copy of the project after Tutorial 7 (not kept) | Why a mask first; threshold by histogram and method; use as mask; count with no classifier. |
| 9 | [Train a classifier](scripts/09-train-a-classifier.md) | 4:45 | 6 | project `particle_study`, `specimen_03` | the project after Tutorial 7 | Classes, painting, Live update, finding and correcting mistakes, saving a version. |
| 10 | [Start from proposed classes](scripts/10-propose-classes.md) | 3:00 | new | project `particle_study`, `specimen_03` | a copy of the project after Tutorial 7 (not kept) | The program groups voxels with no painting and offers the groups as classes. |
| 11 | [Check a classifier](scripts/11-check-a-classifier.md) | 4:40 | 7 | project `particle_study`, `specimen_03` to `specimen_05` | a copy of the project after Tutorial 9 (not kept) | By eye, by uncertainty, and by the honest check on strokes and on another region. |
| 12 | [Use the neighbours](scripts/12-use-the-neighbours.md) | 3:45 | new | project `particle_study`, `specimen_03` | the project after Tutorial 7 with a classifier of few strokes (not kept) | Smooth the result and Second pass: when each helps, when a good score hides a bad picture, and the cure. |
| 13 | [The prediction in 3D](scripts/13-prediction-in-3d.md) | 3:40 | 8 | project `particle_study`, `specimen_03` | a copy of the project after Tutorial 9 (not kept) | Colour the whole scan by class, show one class, look inside, export the masks. |
| 14 | [Count with a classifier](scripts/14-count-with-a-classifier.md) | 4:30 | 9 | project `particle_study`, `specimen_03` | the project after Tutorial 9 | Count the class, the size and shape limits, what is missed, save the result. |
| 15 | [Count all scans and review](scripts/15-review-a-count.md) | 4:30 | 10 | project `particle_study`, all 12 regions | the project after Tutorial 14, with `specimen_06` to `specimen_14` in `RVOX_ANALYSIS_ADD_SCAN` | Run on all scans, then decide about doubtful objects, and know what a review misses. |
| 16 | [Pick and count by hand](scripts/16-pick-by-hand.md) | 3:20 | 11 | `specimen_05` | no project; the scan open on the **3D view** tab | Count bright objects in one scan with picks, without a project or a classifier. |
| 17 | [Compare groups](scripts/17-compare-groups.md) | 4:40 | 12 | project `particle_study`, all 12 regions | the project after Tutorial 15 | Groups, the dot plot, what the test says and does not say, pairs, and the export. |
| 18 | [Updates, sharing and speed](scripts/18-updates-sharing-speed.md) | 2:20 | 13 | project `particle_study` | the project after Tutorial 17, held open by a second program | Update and go back, open a project that is in use, run the speed test. |

No video is longer than 5:00.

Tutorials 1 to 6 show the viewer. Tutorials 7 to 17 are one course about the analysis, in the order of the steps of the
**Analysis** tab. Tutorial 18 stands alone. A person who has only a few bright objects can go from 1 to 16.

## What changed against the old course

- All 13 old topics stay. Their places are new: three tabs, the groups **Look** and **Tools**, **Colours**, **Movie**,
  **Advanced** folds, the steps **1 Mask** to **6 Compare**, the table **All scans**, the start page.
- Five tutorials are new: Find your way (2), Cut out a part of a scan (4), Mask (8), Start from proposed classes (10)
  and Use the neighbours (12). No tutorial was merged or split.
- Tutorial 5 of the old set now starts on the start page of the **Analysis** tab, not in the **Project** menu.
- Captions have 14 words or fewer. Counts that depend on the strokes are mostly shown with a highlight and not said.
- Tutorial 10 teaches the order that works on real data: first a mask, then **Propose** inside the mask.
- Tutorials 8, 14, 15, 16 turn off the **Clump rule**: the particles differ in size, and with the rule on a large
  particle counts as several. 0.3.0 had no switch for this.
- Tutorial 12 starts from its own classifier with fewer strokes (`prepare/12-few-strokes.tour`). It shows a good score
  with a bad picture, and then the cure.

## The example data

All folders are inside the folder that `RVOX_TUTORIAL_DATA` names.

| Folder | What it is | Used in |
|---|---|---|
| `specimen_01`, `specimen_02` | Two real scans of one kind of specimen, as reduced copies: 712 x 712 x 439 voxels of 14.17 µm. | 1 to 6 |

**The 12 regions.** Voxels of 6.68 µm, full resolution.

| Folder | Group in Tutorial 17 | Second grouping | Voxels | mm³ | Used in |
|---|---|---|---|---|---|
| `specimen_03` | Hairy part | Narrow hairy | 470 x 320 x 330 | 14.8 | 7, 9 to 15, 17 |
| `specimen_04` | Hairy part | Narrow hairy | 220 x 320 x 400 | 8.4 | 7, 11, 15, 17 |
| `specimen_05` | Thin sheet | Sheet | 540 x 420 x 310 | 21.0 | 7, 8, 11, 15 to 17 |
| `specimen_06` | Hairy part | Narrow hairy | 380 x 340 x 320 | 12.3 | 15, 17 |
| `specimen_07` | Hairy part | Narrow hairy | 340 x 320 x 320 | 10.4 | 15, 17 |
| `specimen_08` | Hairy part | Wide hairy | 370 x 340 x 330 | 12.4 | 15, 17 |
| `specimen_09` | Hairy part | Wide hairy | 430 x 400 x 300 | 15.4 | 15, 17 |
| `specimen_10` | Thin sheet | Sheet | 470 x 360 x 310 | 15.6 | 15, 17 |
| `specimen_11` | Thin sheet | Sheet | 420 x 420 x 320 | 16.8 | 15, 17 |
| `specimen_12` | Thin sheet | Sheet | 420 x 420 x 320 | 16.8 | 15, 17 |
| `specimen_13` | Thin sheet | Sheet | 420 x 420 x 300 | 15.8 | 15, 17 |
| `specimen_14` | Thin sheet | Sheet | 380 x 400 x 340 | 15.4 | 15, 17 |

**What they are.** They are 12 regions cut out of one scan of one specimen. They do not overlap. They are not 12
specimens. Tutorial 7 says this for the first three, and the title card of Tutorial 17 says it for all.

**They differ in size,** from 8 to 21 mm³. The program compares the count of each scan, not a count for each mm³.

**What the particles are.** Small, bright, compact grains on the hairs and on the thin sheet. Most of the counted ones
are 28 to 65 µm across, that is 4 to 10 voxels. The owner of the data confirmed this.

**The marked particles.** `reference/` holds the place of each one. A program listed all bright spots, then the AI agent
that wrote the first scripts looked at each. It is not a known truth: `specimen_03` was looked at two times, 42 clear
particles, then 53. A person who knows the data must repeat it.

| Region | Clear | Doubtful |
|---|---|---|
| `specimen_03` | 42 (second look: 53) | 30 |
| `specimen_04` | 29 | 22 |
| `specimen_05` | 36 | 59 |

**The groups of Tutorial 17.** The owner decided on 2026-12-28 to use real regions as groups, to show the functions of
the program. The videos say so: a title card at the start, and the words "an example, not a finding".

## Rules for the recording

1. Use a release build of the version that will be released.
2. Window 1600 x 900. `text-scale 1.2`, 30 frames per second, quality 60.
3. A caption or a card stays until a voice has read it, and 0.3 seconds more. `../narration.py` checks this with the
   measured speech in `speech.json`.
4. A caption has 14 words or fewer and one idea. Use `pos=top` when the control is low in the window.
5. Use folders with neutral names for projects and exports, for example `P:/tutorial`.
6. Never show **Tools** > **Diagnostics...**, **Log...**, the log folder or a log file: they show full paths.
7. No species, no names of parts of the body, no words of one use case, no maker or product of a scanner. Say particle,
   object, specimen, region, structure, hair, part with hairs, thin sheet.
8. Look at the picture behind each score. When the picture is visibly wrong, correct the strokes or say it in a caption.
9. Every number that a caption or a highlight states is read again in the recording. When it differs, change the text,
   not the picture.

## Project states

`make.sh` keeps the project after Tutorials 7, 9, 14, 15 and 17 in `OUT/projects`, so that each tutorial can be recorded
again alone.

| Tutorial | Starts from | Keeps |
|---|---|---|
| 7 | no project | `after07` |
| 8, 10 | `after07` | nothing (a copy) |
| 9 | `after07` | `after09` |
| 11, 13 | `after09` | nothing (a copy) |
| 12 | `after07`, then `prepare/12-few-strokes.tour` | nothing (a copy) |
| 14 | `after09` | `after14` |
| 15 | `after14`, with `specimen_06` to `specimen_14` added | `after15` |
| 17 | `after15` | `after17` |
| 18 | `after17` | nothing |

Tutorials 1 to 6 and 16 use no project.
