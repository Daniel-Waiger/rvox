# Tutorial 15: Count all scans and review

Length: 3:24. Data: project `particle_study`, all 12 regions. Tour: `../15-review-a-count.tour`.

## What this tutorial is going to discuss

**Run on all** counts every scan with the same classifier and the same limits. Then comes step 5, **Review**: the program lists the objects that it is not sure about, and a person decides.

Opening card, 12.1 seconds. The title is the name of the tutorial. The lines are:

- Count all other scans with one click
- Decide about the doubtful objects
- What the review does not show
- Export the objects

## Before you start

State at the start: the project after Tutorial 14, with `specimen_06` to `specimen_14` in `RVOX_ANALYSIS_ADD_SCAN`. Watch tutorial 14 first.

## Scenes

Points such as (0.36, 0.32) are fractions of the slice image, or of the 3D view.

| No. | Action | Caption on the screen | The viewer must see | Seconds |
|---|---|---|---|---|
| 1 | Before the recording: **All scans**, 12 rows. | One region is counted. Nine more were added, 12 in all. | One count, the others empty. | 9 |
| 2 | **Run on all 12...**, **Run**. | Click Run on all, then Run. (then) The program counts scan after scan and saves each result. | A progress line, then the end. | 23 |
| 3 | Point down the column **Count**. | All use the same classifier and the same limits. (then) The clump estimate is off, so each number counts objects. | Eleven new numbers. | 13 |
| 4 | Read the warnings, **Close**. | Warnings name scans with other grey values. Check them. (then) The classifier never learned from a sheet. We count them to show the steps. | The lines about grey values. | 15 |
| 5 | Click `specimen_03`, step **5 Review**. | Open the first region, then step 5, Review. (then) It lists 19 objects close to a limit, the least certain first. | The queue with 19 objects. | 12 |
| 6 | Click the first row, look at a slice, click **It is one**. | Click the first one. A limit rejected it, because it is long. (then) On the slice it is one bright particle. Click It is one. | A bright, long particle on a hair. | 22 |
| 7 | Press `A` two times. | Press A when the program is right, for a particle or for debris. | The queue gets shorter. | 10 |
| 8 | Press `R`. | This is a part of the wall, not a particle. Press R to reject it. | One particle fewer. | 9 |
| 9 | **It is one**, `A`, `A`, **It is one**, `A`, `R`, nine times `A`. | Another long one: It is one. Then go on in the same way. (then) This one is a little too small, but it is a clear particle. (then) Two particles touch in one object? Type 2 and click It is 2. | **Nothing to review.** | 30 |
| 10 | Step **4 Count**, **Save result**. | Back in Count, the number includes our decisions: 49. | The count after the review. | 14 |
| 11 | No action. | Now 41 of the 42 marked particles are in the count. | No change. | 6 |
| 12 | Set the view again (not in the video), point at a missed particle. | Here is one that is missing. (then) It is long, a limit rejects it, the program is sure. | A grey object. | 10 |
| 13 | No action. | So an empty review does not mean nothing is missed. | No change. | 7 |
| 14 | Highlight **Export table...**, open **Advanced**, highlight **Export object volume...**. | Export table saves one line for each object. (then) Export object volume gives each object its own number. | Both buttons. | 13 |
| 15 | Click **All scans**. | Eleven counts are not reviewed. Review all for your study. | **reviewed** for one scan only. | 11 |

## Closing card

8.7 seconds. Title: "The program counts fast. A person decides about doubtful objects." Second line: "Next: Tutorial 16, Pick and count by hand"

## Numbers

| What | Value | Where it was read |
|---|---|---|
| Counts of the 12 regions | `FINDINGS.md`, section on 0.4.0 | the table **All scans** |
| Queue of `specimen_03` | 19 objects | the step **5 Review** |
| Count before and after the review | 48 and 49 | the step **4 Count** |
| Marked particles in the reviewed count | 41 of 42 | the places in the saved table, compared with the list |

## Notes for the recorder

- Each decision was made with an enlarged picture of the object on two planes. A person who knows the data must repeat it.
- The queue changes the slice, not the view. The tour moves the view to each object that a caption names.
- The classifier never learned from a sheet. The video says that the sheets are counted to show the steps.
- Keep the project after this tutorial (`after15`).
