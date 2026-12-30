# Checklist for the recording of the 0.4.0 tutorials

The text is ready as a draft. Nothing here was run: no build, no program, no video tool.

## Before the first take

1. Merge all features of 0.4.0 first. Tutorial 10 needs **Propose classes**: compare its script and tour with the
   finished feature and its manual text, and rewrite them. If the feature is not there, leave Tutorial 10 out.
2. Read `docs/manual/09-analysis.md` again for names that changed after 2026-12-30.
3. Build a release build. Follow the build rules of `docs/dev/HANDOVER.md`, section 17: one heavy job at a time.
4. Run `--tour-check` on all 18 tours. `make.sh` does it for each before the take.
5. Do one trial of each tour without looking at the captions, and use `--tour-frames` or the video to check each scene.
   For a failed target, use `dump-targets` at that line. Work in the order of the numbers.

## Variables

| Variable | Value | Set by |
|---|---|---|
| `RVOX_TUTORIAL_DATA` | folder with `specimen_01` to `specimen_14` | you |
| `RVOX_TUTORIAL_WORK` | empty folder with a neutral name, for example `P:/tutorial` | you |
| `RVOX`, `OUT` | the release program, the folder of the raw recordings | you (optional) |
| `RVOX_NO_UPDATE` | 1 | `make.sh` |
| `RVOX_TOUR_WORK` | the work folder | `make.sh` |
| `RVOX_SYSTEM_CHECK`, `RVOX_CACHE_DIR` | `first`, work folder `cache` (1). Record 1 with no other program on the graphics card: it measures the card | `make.sh` |
| `RVOX_OPEN_FOLDER` | `specimen_01` (1) | `make.sh` |
| `RVOX_MOVIE_EXPORT` | `movie/my_movie.mp4` in the work folder (5) | `make.sh` |
| `RVOX_REPORT_DIR` | work folder `report` (2) | `make.sh` |
| `RVOX_CROP_EXPORT` | work folder `substacks` (4) | `make.sh` |
| `RVOX_ANALYSIS_ADD_SCAN` | 03 to 05 (7); 06 to 14 (15) | `make.sh` |
| `RVOX_ANALYSIS_PROJECT` | `particle_study.rvoxproj` in the work folder (8 to 15, 17, 18) | `make.sh` |
| `RVOX_PREDICTION_EXPORT` | work folder `export` (13), about 250 MB | `make.sh` |
| `USERNAME`, `COMPUTERNAME` | `user`, `workstation` (18) | `make.sh` |

Unset `RVOX_ANALYSIS_PROJECT` in your shell before Tutorials 1 to 7 and 16.

## Order and states

Record in the order of the numbers: `bash docs/manual/tours/08/make.sh`. The states `after07`, `after09`, `after14`,
`after15` and `after17` are kept in `OUT/projects` (see `PLAN.md`). A new take of Tutorial 9 or 14 changes the numbers
of all later analysis tutorials: record them again.

## Traps that still apply

- **Strokes decide the numbers.** The slice pane is now larger and the side panel narrower. The stroke points are
  fractions of the image, but check that each stroke lies in the view and paints. The old counts can all change.
- **Start each take from the kept state.** Strokes are saved in the project at once.
- **Colours need about half a second** after a stroke. Wait for them.
- **A pointer that rests on a control opens its tooltip.** Rest it on an empty part of the window.
- **Clumps** (FINDINGS G1): an object over 1.6 times the middle volume counts as a clump. The switch **Clump rule** under
  **Advanced** now turns this off. The tutorials keep the rule on.
- **A picked particle can become a clump** and is then not in the review queue (G2). Pick particles of middle size.
- **Grey-value warnings** show for most regions (G3). Tutorial 11 explains them.
- **The window can change its size** during a tour (G4). Look at the size of each recording.
- **The warning about small groups moves the rows** of the table (G5). Tutorial 17 now uses texts, not window points.
- **A text target is the n-th match in reading order.** A new label on the screen shifts the count.
- **The message after a crash** shows at the next start when the log folder holds a run that did not end well. A tour
  uses its own log folder, which `make.sh` removes before each take.
- **The lock dialog (18):** the first program holds the project for 150 seconds only.
- **Uncertain for the owner:** the regions may not be public (FINDINGS, question 2), and the marks need a person.

## After the recording

1. Change the captions, highlights, scripts and the draft chapter to the numbers of the takes.
2. Make the small copies: `bash docs/manual/tours/08/shrink.sh <folder of the recordings>`. Each must be under 25 MB.
3. Remove the 13 old videos in `docs/manual/video` whose names are no longer used, with `git rm`, one by one.
4. In `docs/manual/tours/check_tutorials.py`, set `VIDEOS` to 18 (17 without Tutorial 10).
5. Rewrite the frame list in `make_pictures.py`: 18 posters, and the pictures listed at the end of the draft chapter.
   Its crop boxes are for the old layout. Then remove the old pictures that no page uses.
6. Move `draft/08-tutorials.md` to `docs/manual/08-tutorials.md`. Its links are written for that place. Fill in each
   `TIME`, and delete the section "Pictures to make from the new videos".
7. Run `python docs/manual/tours/check_tutorials.py` and `python docs/manual/build_html.py --check`.
8. Update the video cards of `site/pages/index.html` (13 videos now) and the video of `site/pages/3d-view.html`
   (`03-make-a-movie.mp4` becomes `05-make-a-movie.mp4`, poster `video-05.jpg`). Run `site/build.py --check`.
9. `docs/workshop/walkthrough.md` names tutorials by number and uses the old layout: change it.
10. `docs/dev/HANDOVER.md`: update the sections on the tutorials.

## YouTube text drafts: changes needed

The package is outside the repository and was not opened. Change these in it:

- 18 videos in place of 13 (17 without Tutorial 10), with the titles and the order of `PLAN.md`.
- New numbers: old 2 to 13 are now 3, 5, 6, 7, 9, 11, 13, 14, 15, 16, 17 and 18.
- Five new descriptions: Tutorials 2, 4, 8, 10 and 12.
- All descriptions: the new names (tabs **Slices** and **Analysis**, **Colours**, **Movie**, the six steps).
- Chapter time stamps and lengths from the new videos.
- "Next" lines and the playlist order.
- New thumbnails.
- Counts and p-values from the new takes, with the words "an example, not a finding" for the comparison.
- No maker or product name of a scanner, and no folder or user name.

## UNVERIFIED marks (55)

Line numbers are those of the tour files as committed.

**`01-look-at-a-dataset.tour`** (2)

- line 81: the lower Window field of the section Colours shows "1" and is the first text "1" on the screen.
- line 116: the drag points must start on the top face of the box in the new, wider 3D view.

**`03-measure-a-structure.tour`** (3)

- line 22: the number box of the slice shows "219" as a text of its own.
- line 53: the length text of line 1 is "2.572 mm" (from the last recording).
- line 134: the volume text is "volume 0.5072 mm³" (from the last recording).

**`04-cut-a-part.tour`** (4)

- line 41: drag distances of the crop handles for this specimen and view.
- line 48: drag distance that keeps the box on the specimen.
- line 54: drag distance of the ring knob.
- line 77: the outline points must enclose a part of the specimen in the Front view.

**`05-make-a-movie.tour`** (1)

- line 61: the drag points must start on the top face of the box.

**`06-light.tour`** (2)

- line 71: the first text "Camera" on the screen is the choice of "Light moves with", not the section bar.
- line 77: the text "Specimen" is on the screen one time (no project is open).

**`07-analysis-project.tour`** (2)

- line 29: the button of the start page fills the list from RVOX_ANALYSIS_ADD_SCAN as the menu entry does.
- line 74: the place of the first of the three pictures below the table.

**`08-mask-and-count.tour`** (2)

- line 47: the place of the line after "2 levels", and the end place that keeps the bright spots only (near grey value 204 of 255).
- line 53: place of a particle on the slice.

**`09-train-a-classifier.tour`** (1)

- line 24: all stroke positions of this tutorial. They are those of the last recording; the slice pane is now larger, so check that each stroke lies in the view and paints.

**`10-propose-classes.tour`** (7)

- line 21: the whole tutorial. It is written from the layout brief ("Propose classes": e-means clustering of the feature vectors, no painting). Check every control name, the number of steps and the pictures against the finished feature.
- line 28: name and id of the button "Propose classes".
- line 30: what says that the groups are ready.
- line 47: how a proposed group is named.
- line 55: how a proposed group is dropped.
- line 60: the button that takes the groups as classes.
- line 65: whether training is needed after the groups become classes.

**`11-check-a-classifier.tour`** (5)

- line 78: "97 %" and "72 %" are from the last recording.
- line 91: the text of the warning and the number of strokes are from the last recording.
- line 115: the stroke positions on specimen_04 are those of the last recording.
- line 159: the entry of the open list is the only text "specimen_04" on the screen (the project line is folded).
- line 168: "specimen_04: 95 % right" is from the last recording.

**`12-use-the-neighbours.tour`** (3)

- line 29: a place with speckle on this slice.
- line 52: the list entries are the only texts with these words on the screen.
- line 114: the entry "Off" is the only text "Off" on the screen.

**`13-prediction-in-3d.tour`** (5)

- line 42: the places of the white spots and of the wall in the 3D view.
- line 77: the second text "Specimen" and "Hair" are the check boxes of the panel (the first ones are in the legend of the picture).
- line 86: places of particles in the 3D view.
- line 95: the place of the column of small pieces.
- line 115: the third "1.000" and the third "0.000" on the screen are the two Z fields.

**`14-count-with-a-classifier.tour`** (4)

- line 42: the entry "Particle" of the open list is the second text "Particle" on the screen.
- line 105: the small particle must lie at this place of the slice in the new pane.
- line 124: the two strokes are those of the last recording; check that each paints a small particle.
- line 164: places of clumps in the 3D view.

**`15-review-a-count.tour`** (6)

- line 53: the place of the list of warning lines in the window that shows after the run.
- line 72: the text of the first row of the queue (ids and sizes follow from the strokes).
- line 77: the second text "Slices" is the button of the bar over the picture (the first is the tab).
- line 81: the place of the object on the slice.
- line 95: the number of clicks and their order follow from the queue of the new take.
- line 180: the place of the missed particle in the 3D view.

**`16-pick-by-hand.tour`** (4)

- line 39: the first Window field of Colours shows "64" (0.25 of 255) and is the first text "64" on the screen.
- line 71: the three picks. They are converted from window points of the last recording; click real particles of middle size.
- line 116: the text of the first clump row (ids follow from the picks).
- line 122: the number of clumps in the queue.

**`17-compare-groups.tour`** (4)

- line 45: the whole block of group choices: text[n] counts the "-" cells and the group names in reading order.
- line 119: places of the two groups in the plot.
- line 186: the block of choices in the column Shape, top to bottom: 03 04 Narrow, 05 Sheet, 06 07 Narrow, 08 09 Wide, 10 to 14 Sheet.
- line 246: the entry "Shape" of the open list is the only text "Shape" on the screen.
