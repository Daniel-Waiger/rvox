# Tutorial 15: Count all scans and review

Length target: 4:30 (at most 5:00). The waits of the draft tour add up to about 3:13. Data: project `particle_study`, all 12 regions. Tour: `../15-review-a-count.tour`.

## What this tutorial is going to discuss

**Run on all** counts every scan with the same classifier and the same limits. Then comes step 5, **Review**: the program lists the objects that it is not sure about, and a person decides.

Opening card, 8 seconds. The title is the name of the tutorial. The lines are:

- Count all other scans with one click
- Decide about the objects that the program is not sure about
- What the review does not show
- Export the objects

## Before you start

State at the start: the project after Tutorial 14, with `specimen_06` to `specimen_14` in `RVOX_ANALYSIS_ADD_SCAN`. Watch tutorial 14 first.

## Scenes

Points such as (0.36, 0.32) are fractions of the slice image, or of the 3D view.

| No. | Action | Caption on the screen | The viewer must see | Seconds |
|---|---|---|---|---|
| 1 | Before the recording: **All scans**, 12 rows. | One region is counted. Nine more were added, 12 in all. | One count, the others empty. | 9 |
| 2 | **Run on all 12...**, **Run**. | Click Run on all, then Run. (then) The program counts scan after scan and saves each result. | A progress line, then the end. | 12 |
| 3 | Point down the column **Count**. | All use the same classifier and the same limits. | Eleven new numbers. | 6 |
| 4 | Read the warnings, **Close**. | Warnings name scans with other grey values. Check them. | The lines about grey values. | 8 |
| 5 | Click `specimen_03`, step **5 Review**. | Open the first region, then step 5, Review. (then) It lists clumps and objects close to a limit. | The queue. | 12 |
| 6 | Click the first clump, look at a slice, click **It is one**. | A clump is much larger than a typical particle. (then) This is one large particle. Click It is one. | A large single particle. | 18 |
| 7 | **It is one** six times, **It is 2**, **It is one**. | Decide about each clump. Most are one particle. (then) One is two that touch: click It is 2. | The queue gets shorter. | 19 |
| 8 | **It is one** on a long object. | This one is long, so a limit rejected it. (then) It is a real particle with an odd shape. Click It is one. | No more in the queue. | 9 |
| 9 | Press `A`. | Press A when the program is right. | The queue moves on. | 8 |
| 10 | `R`, `R`, `A`, `A`, `R`, **It is one**, `R`, **It is one**, `A`, `A`, `A`. | Press R for a piece of a hair. (then) Use It is one for a small particle that was rejected. | **Nothing to review.** | 20 |
| 11 | Step **4 Count**, **Save result**. | Back in Count, the number includes your decisions. | The count after the review. | 12 |
| 12 | No action. | Now 40 of the 42 marked particles are in the count. | No change. | 6 |
| 13 | Set the view again (not in the video), point at a missed particle. | Here is one that is missing. (then) It is long, a limit rejects it, the program is sure. | A grey object. | 10 |
| 14 | No action. | So an empty review does not mean nothing is missed. | No change. | 7 |
| 15 | Highlight **Export table...**, open **Advanced**, highlight **Export object volume...**. | Export table saves one line for each object. (then) Export object volume gives each object its own number. | Both buttons. | 12 |
| 16 | Click **All scans**. | Eleven counts are not reviewed. Review all for your study. | **reviewed** for one scan only. | 10 |

## Closing card

7 seconds. Title: "The program counts fast. A person decides about doubtful objects." Second line: "Next: Tutorial 16, Pick and count by hand"

## Numbers

"From the last recording" means the 0.3.0 videos. Read each number again in the new take.

| What | Value | Mark |
|---|---|---|
| Counts of the 12 regions | see `FINDINGS.md` | from the last recording |
| Count of `specimen_03` before and after the review | 67 and 53 | from the last recording |
| Marked particles in the reviewed count | 40 of 42 (stated in scene 12) | to measure: change the caption to the new number |
| Queue | 24 rows, the ids of the old take | to measure |

## Notes for the recorder

- Do a trial up to the queue first. Then write down the ids and the decisions, and change scenes 6 to 10 to match.
- The review moves the camera. The tour sets the view again with the recording paused.
- Keep the project after this tutorial (`after15`).
- The tour has 6 UNVERIFIED comments. `../RECORDING.md` lists them.
