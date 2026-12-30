# Tutorial 10: Start from proposed classes

Length target: 3:00 (at most 5:00). The waits of the draft tour add up to about 1:41. Data: project `particle_study`, `specimen_03`. Tour: `../10-propose-classes.tour`.

## What this tutorial is going to discuss

**This script is a draft. The feature is being built. Every control name in it is to be confirmed.** Painting from nothing is slow. **Propose classes** groups voxels that look alike, with no painting, and offers the groups as classes. You decide which groups mean something.

Opening card, 8 seconds. The title is the name of the tutorial. The lines are:

- Let the program group the voxels
- Look at the groups on the slice
- Keep, rename or drop a group
- Train from the kept groups

## Before you start

State at the start: a copy of the project after Tutorial 7 (not kept). Watch tutorial 9 first.

## Scenes

Points such as (0.36, 0.32) are fractions of the slice image, or of the 3D view.

| No. | Action | Caption on the screen | The viewer must see | Seconds |
|---|---|---|---|---|
| 1 | Before the recording: `specimen_03`, step **2 Train**, no strokes. | Nothing is painted yet. Painting from nothing takes time. | A slice without colour. | 6 |
| 2 | Click **Propose classes** (name to be confirmed). | Click Propose classes. The program groups similar voxels. | Progress, then groups. | 10 |
| 3 | No action. | It needs no painting. It compares the features of voxels. (then) A group is only a set of voxels that look alike. | Each group in its own colour. | 12 |
| 4 | Point at the groups on the slice. | Look at the slice. What does each colour show? | Coloured areas. | 11 |
| 5 | Name a group (control to be confirmed). | Give a useful group a name, for example Specimen. | A name in the class list. | 7 |
| 6 | Drop a group that mixes things (control to be confirmed). | Drop a group that mixes two different things. | One group fewer. | 8 |
| 7 | Accept the groups as classes (control to be confirmed). | Keep the groups. They become classes that you can train. | Classes in the list. | 8 |
| 8 | Click **Train now**. | Click Train now. Then look for mistakes, as before. | A prediction. | 7 |
| 9 | Paint one correction. | Small particles may be in no group of their own. (then) Then add a class yourself and paint a few strokes. | The mistake is gone. | 12 |
| 10 | No action. | A proposal is a start, not a result. Check it. | No change. | 6 |

## Closing card

7 seconds. Title: "A proposal is a start. You still judge it, and you still check it." Second line: "Next: Tutorial 11, Check a classifier"

## Numbers

"From the last recording" means the 0.3.0 videos. Read each number again in the new take.

| What | Value | Mark |
|---|---|---|
| Number of groups | chosen by the program or by a control | to measure |
| Time for the proposal | a few seconds | to measure |

## Notes for the recorder

- Record this only when the feature is in `main`. Before that, read the manual text of the feature and rewrite the script and the tour.
- Do not claim that a group is right. Show one group that is mixed, if there is one.
- If the feature is not in the release, leave this tutorial out and renumber 11 to 18 down by one.
- The tour has 7 UNVERIFIED comments. `../RECORDING.md` lists them.
