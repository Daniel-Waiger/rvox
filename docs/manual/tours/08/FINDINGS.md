# Findings from the trials of the tutorials

Date: 2026-12-27. Program: `main` at `aa3dab3` (version 0.2.1 in `Cargo.toml`), release build, Windows, two
graphics cards of one model. Data: reduced copies of two real scans. Every step was done by a tour in
the real program, and the pictures were looked at.

## What worked on real data

- **Training.** 6 strokes gave a usable picture of dense, soft and background. After 13 strokes on one
  slice, the other slices were right by eye, with small mistakes.
- **Borders.** With strokes only inside the materials, the bright edge of the specimen was called
  dense. One stroke along the inner side of the border corrected it, also far from the stroke.
- **The second scan.** The classifier learned from specimen_01 only. The colours on specimen_02 were
  right by eye without new strokes.
- **The honest check.** Out-of-bag 98 %, held-out strokes 88 %, recall of Dense 58 %. This is a good
  lesson: the same classifier, two very different numbers. The score on easy strokes of specimen_02 was
  100 %, which is a second lesson.
- **Grey-scale check.** It says "same (8 %)" for the pair, below its limit of 10 %.
- **Prediction in 3D, class filter, clip box, stop at "not current", export:** all as in the manual.
- **Counting with a known answer** (test spheres of 200 µm, 14 voxels across):

| Scan | Way | Count | Right answer |
|---|---|---|---|
| specimen_01_spheres | classifier version 1, no strokes on small borders | 23 (3 358 objects found) | 24 |
| specimen_01_spheres | classifier version 2, 7 more strokes | 24 (427 found) | 24 |
| specimen_02_spheres | version 2, never trained on this scan | 14 | 15 |
| specimen_02_spheres | after the review of 7 objects | 15 | 15 |
| specimen_02_spheres | version 1 (not in a tutorial) | 18 | 15 |
| specimen_01_spheres | 3 picks and **Find all like these** | 18 | 24 |
| specimen_01_spheres | 5 more picks | 24 | 24 |

  For the classifier results of versions 1 and 2 on scan 1, and for the reviewed result on scan 2, the
  places of the objects were compared with the places of the spheres. No object was counted that is not
  a sphere. The spheres are much brighter than the specimen, so this is an easy case. It
  says nothing about faint objects.

## What did not work on real data

- **The real scans hold no countable small objects.** Cavities were tried: a class for cavities with
  larger feature sizes, and a count. The program found 1 287 objects. The count was 526 with the start
  limits and 5 with a lower limit of 150 µm. Cavities are long, branched and of all sizes. The rules of
  the count expect round objects of one size. Do not make a tutorial of it.
- **A classifier cannot tell a cavity from the air outside** with the start features: both are dark. Larger
  sizes helped but did not solve it.
- **A third specimen.** The folder of the third scan holds only two preview pictures and no slices. The
  scan must be reconstructed first.

## Defects and confusing behaviour

| No. | Severity | What | How to reproduce | Blocks a tutorial? |
|---|---|---|---|---|
| F1 | High | A number typed into the second size limit becomes a wrong number. Typing `300` gave 10040, `250` gave 15040, `2000` gave 70000. The wrong limit is used at once and can be saved. | Section **Count**, a count on the screen. Click the second field of **One particle**, select all, type `300`, `Enter`. Cause: `repair_limits` in `rvox-ui-analysis/src/count.rs` lifts the value to the first limit after the first digit. | No. The scripts do not type it. The manual says that you can. |
| F2 | High | The names of the classes are lost when the program closes before the classifier is saved. The painted voxels are kept. A renamed class is "Particle" again, an added class is "Class 4". The count then uses another class or name than the user set. | Project, rename Particle to Dense, paint, close the program, open the scan again. | No. The scripts save the classifier. |
| F3 | Medium | **Save as v2** saves the old classifier when strokes were painted while **Live update** was off. Nothing says that the new strokes are not in it. Version 2 then gives the same count as version 1. | Train, save, turn **Live update** off, paint, save. | No, but it spoiled a trial of tutorial 9. |
| F4 | Medium | A sphere that was joined to a wrong edge became "elongated" with confidence 1, so the review queue did not show it. The queue shows only objects near a limit. A user can think that an empty queue means a complete count. | Tutorial 9, version 1: the missing sphere is not among the 73 objects to review. | No. Tutorial 9 explains it. |
| F5 | Medium | The colours of one slice need 1.0 to 1.5 s after each stroke. The whole scan needs 0.8 to 1.0 s. The preview of a slice seems not to use the new fast way. | Line **Runs on** and the line below **Current**. | No. It makes tutorial 6 slower. |
| F6 | Medium | An object can be a clump although it is below the second size limit: when its volume is more than 1.6 times that of a typical particle. The screen and the manual do not say this. | Set a very large second limit. Clumps remain. | No. |
| F7 | Medium | `docs/changes.json` has no entry for the wipe line, the honest check, the grey-scale check, the shape limits, the surface rule, drafts, the object volume, the fast prediction, group changes or the project lock. The version is still 0.2.1, the number of a version that was already made without these parts. | **Help** > **What's new...** | Yes, for the recording: the videos show "RVox 0.2.1". Set the new version first. |
| F8 | Low | With `RVOX_NO_UPDATE` set, the window that offers a new version cannot be shown, also with a local feed file. | Set `RVOX_NO_UPDATE` and `RVOX_UPDATE_FEED`, click **Check for updates...**. | Partly: tutorial 13 describes this window in words only. |
| F9 | Low | The status bar after an export, the window for a new project and the section **Project** show the full folder. | Any export. | No, with neutral folders. |
| F10 | Low | A double-click on the slice fits the image, but with **Paint** on it paints two dots. | **Paint** on, double-click. | No. |
| F11 | Low | The 3D wand needs an exact click. Beside a small object the status bar says only "Nothing new to pick there." | Tutorial 11, click 10 points beside a sphere. | No. |
| F12 | Low | With the result of a check open, the button **Save as v1** can be below the window. A tour click on it is lost without an error. | Slice view, **Classifier** open, **Check held-out strokes**, 900 points high. | No. Close **Classifier** first. |
| F13 | Low | The demo project and the example data both have scans with the name `specimen_01`. | `make_analysis_demo`. | No. Tutorial 12 has a title card. |
| F14 | Low | Chapter 9 still says under Limits that the analysis tools were not tested on real scans, on a graphics card or on Windows. The trials did this for two scans. | `09-analysis.md`, Limits. | No. |

F1, F2 and F12 were seen again on the merged program. F6 and F10 were seen on the program before the
merge; for F6 the rule is still in the code.

## Times

Release build, copies of 223 MB from the program's cache, two graphics cards.

| Step | Time |
|---|---|
| Open a scan | less than 0.1 s |
| Train after a stroke (11 000 voxels) | 0.1 s |
| Colours of one slice | 1.0 to 1.5 s |
| **Check held-out strokes**, **Score on this scan** | less than 1 s |
| Prediction of the whole scan (223 million voxels) | 0.8 to 1.0 s |
| Prediction inside a clip box (12 to 20 % of the scan) | 0.4 to 0.5 s |
| Count from the classifier | 4 to 6 s |
| **Find all like these** | 9 s |
| Export of the prediction (1 756 files, 890 MB) | 0.7 s |
| **Run on all**, one scan | 5 s |

Before the merge, the prediction of the whole scan took 14.8 s with a release build. With a debug build it
was not ready after 300 s.

## How the reduced copies were made

The tool is `crates/rvox-app/examples/reduce_scan.rs`, with a test on synthetic data
(`crates/rvox-app/tests/reduce_scan.rs`). The top of the file explains the options.

```text
reduce_scan <scan folder> <out>/specimen_01 --step 2 --average 2 --crop 144,856,148,860,0,439 --grey 0,85
reduce_scan <out>/specimen_01 <out>/specimen_01_spheres --spheres 24,200,225
```

- Each source scan was read one time or came from the program's cache. One thread, one scan at a time.
- `--step 2` loads as the program does it: each second slice, and pixels averaged in 2 x 2. `--average 2`
  then averages blocks of 2 x 2 x 2. The voxel size goes from 3.54 to 14.17 µm.
- The crop is a square around the container. It leaves out empty corners.
- `--grey` stretches the used part of the grey scale to 0 to 255. The two scans were reconstructed with
  different limits: the same material had grey values about 8 % higher in the second scan. The second
  copy was made with `--grey 0.445,92.2`, which stands for the same material values as `0,85` in the first
  one. After this, the most frequent grey value of the material still differs by about 6 of 255.
- A copy holds voxels, the voxel size and the new name. All files of the copies were searched for the names,
  dates and folders of the source. There were 76 hits in 1 760 files, all of them chance matches of 4 characters
  between voxel values. No hit is in a header of a picture, in a log or in a file name.

## Questions for the owner

1. **Publication.** The videos show the outside and the inside of two specimens from a running study, and
   the shape says what kind of specimen it is, although no text does. Does the group that owns the scans agree to a public
   video channel? The second specimen was not in public pictures before.
2. **Test spheres.** Is a real scan with added spheres right for the counting tutorials? The videos say it on
   the screen. The other way is the synthetic demo project.
3. **Version.** Which version number do the videos show? It must be one that a user can download.
4. **Third scan.** Reconstruct it with the same limits as the others, if you want a third specimen in the
   tutorials. No script needs it.
5. **F1 and F2** can cost a user a wrong count. Correct them before the videos are published?
