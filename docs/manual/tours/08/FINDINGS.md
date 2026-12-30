# Findings from the trials of the tutorials

Date: 2026-12-28. Program: version 0.3.0, release build of `feat/videos` (`main` and the tour additions), Windows,
two graphics cards of one model. Data: `specimen_03`, `specimen_04` and `specimen_05` (see `PLAN.md`). A tour did
each step in the real program, and the pictures were looked at. "By eye" means the count by eye of `PLAN.md`: made
by the AI agent that wrote the scripts, not a known truth.

## What worked on real particles

- **Particle against hair.** 9 strokes on one slice gave a usable picture. But hairs that the slice cuts across got a
  core of the class Particle: 1 302 objects in the count. 7 short strokes of Hair on another slice and 5 strokes
  more on the first one corrected this: 260 objects, and one counted object that is no particle by eye.
- **Whole small particles.** This classifier (version 1) called the edge of small particles Hair, so they were too
  small for the limit. Two strokes over whole small particles gave version 2. It finds 38 of the 42 clear
  particles; version 1 finds 30.
- **Other regions.** Version 2 learned from `specimen_03` only. On the other two regions it found most
  clear particles without new strokes.
- **Checks.** Version 1: out-of-bag 100 %, held-out strokes 96 % (Particle: recall 97 %, precision 72 %), score on
  `specimen_04` 95 % (Particle: 94 % and 100 %).
- **Prediction in 3D with only the class Particle** shows the mistakes at once: a column of very small pieces in the
  specimen wall.
- **Maximum intensity** shows the particles on the hairs and on the sheet well. In front of the specimen wall it does
  not: the wall is almost as bright.
- **Picking on the thin sheet** needs no classifier: with **Isosurface** and a lower window of 0.8, the sheet is gone.

## Counts against the count by eye

Limits: 28 to 90 µm, sphericity 0.6, elongation 2.5.

| Region | Way | Number on the screen | Objects counted | Clear ones found | Counted, but doubtful by eye | Counted, no particle by eye |
|---|---|---|---|---|---|---|
| `specimen_03` | version 1 | 62 | 39 | 30 of 42 | 9 | 1 |
| `specimen_03` | version 2 | 67 | 48 | 38 of 42 | 10 | 1 |
| `specimen_03` | version 2, after the review | 53 | 52 | 40 of 42 | 11 | 1 |
| `specimen_04` | version 2, not reviewed | 46 | 35 | 24 of 29 | 6 | 5 |
| `specimen_05` | version 2, not reviewed | 66 | 43 | 32 of 36 | 9 | 2 |
| `specimen_05` | 3 picks and **Find all like these**, clumps corrected | 32 | 32 | 30 of 36 | 1 | 1 |

Two clear particles that touch can be one object, so the columns do not always add up. The review was made by the
same eye as the count by eye, so the two are not independent.

What goes wrong, by kind:

- **Clumps** (the largest error): a large single particle counts as 2 to 7. See G1.
- **Too small:** particles near 28 µm are 4 voxels across. A small change of the classifier moves them over the limit.
- **Long shape:** one clear particle has an elongation of 4 and is rejected with confidence 1. The review does not
  show it.
- **Doubtful spots:** at 4 voxels, nobody can tell a small particle from the base of a hair. Two looks at the same
  region gave 42 and 53.

## The groups of tutorial 12

Classifier version 2 learned from `specimen_03` only. **Run on all** counted the other 11 regions in 11 seconds. Only
`specimen_03` is reviewed. The regions 06 to 14 have no count by eye, so nobody checked these numbers.

| Hairy part | Count | Thin sheet | Count |
|---|---|---|---|
| `specimen_03` (reviewed) | 53 | `specimen_05` | 66 |
| `specimen_04` | 46 | `specimen_10` | 0 |
| `specimen_06` | 142 | `specimen_11` | 15 |
| `specimen_07` | 195 | `specimen_12` | 19 |
| `specimen_08` | 237 | `specimen_13` | 41 |
| `specimen_09` | 228 | `specimen_14` | 2 |

- Two groups: medians 168.5 and 17, Mann-Whitney U 34, p 0.00866, effect -0.89.
- Mean diameter: medians 35.24 and 34.05 µm, p 0.662. `specimen_10` has no value.
- Three groups (narrow hairy 4, wide hairy 2, sheet 6): Kruskal-Wallis H 7.82, p 0.00519. No pair is below 0.05 after the
  correction: 0.143, 0.114 and 0.143.
- These p-values hold only for independent specimens. The regions come from one specimen. The numbers show how the screen
  works, not a result.

## Defects and confusing behaviour

| No. | Severity | What | How to reproduce | Blocks a tutorial? |
|---|---|---|---|---|
| G1 | High | An object with more than 1.6 times the volume of the middle particle becomes a clump, also inside the size limits. There is no control to turn this off. When the particles have different sizes, the count is much too high: 67 for 48 objects, 66 for 43, 51 for 32. Each clump must be corrected by hand. | Tutorials 9, 10 and 11. | No. Tutorials 9 to 11 teach it. A check box **Large objects are clumps** would solve it. The rule stays for now. |
| G2 | Medium | A particle that the user picked can become a clump of 2 by the same rule. It is then not in the review queue, because a picked object counts as decided. | Tutorial 11 with the picks (339, 608) and (193, 576). | No. The script picks other particles. |
| G3 | Low | The grey-scale check says "differs" for 10 of 11 regions of the same scan (10 to 100 %), because they hold less thick material. The list after **Run on all** is then long. | Tutorials 7 and 10. | No. Tutorial 7 explains it. |
| G4 | Low | In one trial, the window of a running tour changed from 1600 x 900 to 1280 x 720 points. The tour went on, and its later clicks missed. The cause was not found. It did not happen again. | Not known. | Look at the size of the pictures after each recording. |

From the first trials (2026-12-27): F1, F2, F3, F6, F12 and F14 are corrected in version 0.3.0. The new trials use the
typed limits (F1), the kept class names (F2) and the warning about new strokes (F3), and all three work. Still open, and
no obstacle: F4 (the review does not show an object that is rejected with confidence 1), F5 (a slice needs 0.4 s,
a whole region 0.2 s), F8 (no update window with `RVOX_NO_UPDATE`), F9 (full folders on the screen), F10 (a double-click
paints), F11 (the wand needs an exact click), F13 (scans with the same name in the demo project).

| G5 | Low | In the table of the **Datasets** tab, the warning about small groups moves all rows down when it appears. A click for the next row can then hit another row. | Tutorial 12, choose the group of the seventh scan. | No. The trial tour uses the right points. |

## Times

| Step | Time |
|---|---|
| Train after a stroke | less than 0.1 s |
| Colours of one slice of `specimen_03` | 0.4 to 0.5 s |
| **Check held-out strokes**, **Score on this scan** | less than 1 s |
| Prediction of `specimen_03` (50 million voxels) | 0.2 to 0.4 s |
| Count from the classifier | about 1 s |
| **Run on all**, two regions | less than 3 s |
| **Find all like these** on `specimen_05` | 2 to 3 s |
| Export of the prediction (1 650 files, 248 MB) | 0.3 s |

## How the regions were made

The scan has 2 511 slices of 3 712 x 3 712 voxels. This is far too large for an example, and a reduced copy would lose
the particles. So the regions keep the full resolution.

- One look at each 12th slice gave coarse projections, to choose the regions. Then the slices that hold the regions were
  read one time, with one thread, into scratch volumes. The regions were cut from these with `reduce_scan`.
- `reduce_scan` can now cut a box out of a folder of slices without reading the rest:
  `reduce_scan <scan folder> <out>/specimen_03 --crop X0,X1,Y0,Y1,Z0,Z1`. A test compares this with a crop of the whole
  volume.
- The grey values are those of the scan. Nothing was stretched.
- The upper and the lower part of the scan have different noise and background values. 10 regions lie in the lower part, with
  less noise. `specimen_08` and `specimen_09` lie in the upper part. `specimen_03` starts 2 slices after the join, so its
  first 8 slices are a little noisier.
- For the regions 06 to 14, the 1 590 slices that hold them were read one time, with one thread, in 3 minutes.
- All 3 912 files of the 12 regions were searched for the names and folders of the source. The only hits were chance
  matches of 3 letters between voxel values. None is in a header, a log or a file name.

## Questions for the owner

1. A person who knows the data must repeat the count by eye, at least for `specimen_03`. Which of the small bright spots
   (28 µm and less) are particles?
2. May the 12 regions be shown in public videos?

# Findings from the recording of the 0.4.0 tutorials

Date: 2026-12-30. Program: 0.4.0.

## The classifier

- **Where nobody painted, nobody checked.** The first strokes of Tutorial 9 had no Background beside the hairs and the
  wall. Dark air in the gaps, at the end of the hollow and in the noise around the specimen was then called Hair. The
  checks gave 97 to 100 %, because they test painted voxels only. Six strokes of Background removed most of it.
- **A stroke beside the thing teaches the wrong thing.** Two Hair strokes of 0.3.0 lay partly in the dark gap next to the hair.
- **Second pass on few strokes:** the hairs run together, with 97 % in the check. Three Background strokes in wide gaps
  separate a part of them, five more in narrow gaps most of them, also on a slice without strokes. With the first two or
  three strokes only, the cure is not complete.
- **A classifier that never saw a sheet** calls almost the whole sheet Hair. The particles on it are still found.

## Counts without the clump rule

Classifier version 2 of Tutorial 14, 28 to 90 µm, clump rule off. Only `specimen_03` is reviewed.

| Hairy part | Count | Thin sheet | Count |
|---|---|---|---|
| `specimen_03` (reviewed) | 49 | `specimen_05` | 44 |
| `specimen_04` | 36 | `specimen_10` | 0 |
| `specimen_06` | 107 | `specimen_11` | 7 |
| `specimen_07` | 131 | `specimen_12` | 12 |
| `specimen_08` | 149 | `specimen_13` | 35 |
| `specimen_09` | 165 | `specimen_14` | 0 |

| Region | Way | Objects counted | Clear ones found |
|---|---|---|---|
| `specimen_03` | version 2 | 48 | 38 of 42 |
| `specimen_03` | version 2, after the review | 49 | 41 of 42 |
| `specimen_05` | 3 picks and **Find all like these** | 32 | 29 of 36 |

"Found" means: the marked place lies inside the box around a counted object, or at most 2 voxels beside it.

## Small defects of the program

| No. | What | Where |
|---|---|---|
| H1 | The status bar keeps the first count ("Counted 74 particles") after a change of the limits or of the clump rule. | step 4 Count |
| H2 | The message about other grey values says "See the Training section". The warning is in the step 3 Check. | status bar |
| H3 | A step bar below a long open fold is out of view, and a click on its target fails in a tour ("outside the visible part of the side panel"). A person must scroll. | tour engine |
| H4 | On the tab Slices the side panel takes more than half of the window when the table of measurements is wide. | tab Slices |
