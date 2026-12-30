# Tutorial 10: Count all scans and review

Length: 3:43 minutes (recorded). Data: project `particle_study` after Tutorial 9, with `specimen_06` to `specimen_14` added. Recording tour: `10-review-a-count.tour`.

## What this tutorial shows

Opening card, 8 seconds. The title is the name of the tutorial. The lines are:

- Count all other scans with one click
- Decide about the objects that the program is not sure about
- What the review does not show
- Export the objects

## Before you start

Do Tutorial 9 first. Classifier version 2 and one count are saved. Nine more regions are in the project.

## Scenes

Points such as (0.36, 0.32) are fractions of the slice image, or of the 3D view. The captions are final.

| No. | Action | Caption on the screen | Wait until you see | Seconds |
|---|---|---|---|---|
| 1 | Before the recording: tab **Datasets**, section **Project** closed. Highlight **Add scans...**, then the table. | One region is counted. We added nine more regions with Add scans. Now the project has 12 scans. | 12 rows. specimen_03: 67. The others: no result. | 9 |
| 2 | Click **Run on all 12...**, then **Run**. Wait 11 s. | Click Run on all, then Run. The program counts one scan after the other and saves each result. | **Counted 11 of 11 scans.** | 19 |
| 3 | Highlight the column **Count**. | Eleven scans in about 12 seconds, with the same classifier and the same limits. The counts go from 0 to 237. | 46, 66, 142, 195, 237, 228, 0, 15, 19, 41, 2. | 9 |
| 4 | Highlight the amber lines above the table. | Ten lines warn about other grey values. These regions hold less thick material. Tutorial 7 says why. | The list in the box. It scrolls. | 9 |
| 5 | Click **Close**. Click the tab **3D view**. Close **Count**. Highlight the queue of **Review**. | Open the first region. Review lists 24 objects that are clumps or are close to a limit. | 24 rows. The first 9 are clumps. | 10 |
| 6 | Click the row **#3 clump ×3**. Click the tab **Slice view**. Zoom in at (0.63, 0.07). Click the tab **3D view**. Click **It is one**. | A clump is an object much larger than a typical particle. Look: this is one large particle. Click It is one. | One white object on the slice. Then 23 rows are left. | 16 |
| 7 | Click **It is one** 6 times, then **It is 2**, then **It is one**, with 1.2 s between. | Decide about each clump in the same way. Most are one particle. One is two that touch: click It is 2. | #457 is selected. | 14 |
| 8 | Point at the row **#457 elongated**. Click **It is one**. | This object is long, so a limit rejected it. But it is a real particle with an odd shape. Click It is one. | #14 is selected. | 9 |
| 9 | Press `A`, click **It is one**, press `A`. | Press A when the program is right. | #11 debris is selected. | 7 |
| 10 | Go through the last 11 rows: `R`, `R`, `A`, `A`, `R`, **It is one**, `R`, **It is one**, `A`, `A`, `A`. | The last rows are small. Press R for a piece of a hair. Click It is one for a small particle that was rejected. | **Nothing to review.** | 18 |
| 11 | Open the section **Count**. Highlight the number. Click **Save result**. | 53 particles, after 67 before the review. Click Save result: it stores the number and your decisions. | **53 particles**. | 10 |
| 12 | No action. | Compare with the marked particles of Tutorial 9: 40 of the 42 clear ones are now in the count. | The mark **R** of the scan is green. | 8 |
| 13 | Set the start view again (not in the video). Point at the object near (0.80, 0.38) of the 3D view. | This is one of the two that are missing. Its shape is long, so a limit rejects it, and the program is sure. | A grey object with no colour. | 9 |
| 14 | No action. | So it was never in the review. An empty review does not mean that nothing is missed. | No change. | 8 |
| 15 | Highlight **Export table...**, then **Export object volume...**. | Export table saves one line for each object. Export object volume gives each object its own number. | Both buttons. | 9 |
| 16 | Click the tab **Datasets**. | The other 11 counts are not reviewed yet. In your own study, review them all before you use them. | 53 reviewed. The others: not yet. | 8 |

## Closing card

7 seconds. Title: "The program counts fast. A person decides about the doubtful objects." Second line: "Next: Tutorial 11, Pick and count by hand"

## Numbers and settings

| What | Value |
|---|---|
| Queue in this order | #3, #8, #21, #33, #123, #140, #187, #330, #752 (clumps); #457, #14, #188, #854, #11, #160, #745, #876, #148, #72, #235, #836, #829, #765, #871 |
| Decisions | #330: 2. One: #3, #8, #21, #33, #123, #140, #187, #752, #457, #188, #72, #836. `A`: #14, #854, #745, #876, #829, #765, #871. `R`: #11, #160, #148, #235 |
| Results that must show | the counts of scene 3 after the run; 67 before the review, 53 after it |

## Notes for the recorder

- `RVOX_ANALYSIS_ADD_SCAN` holds specimen_06 to specimen_14. The program adds them when it starts, before the recording: the file window cannot be recorded.
- The run needs about 12 seconds and stays in the video: the progress line shows each scan.
- The review moves the camera. The tour sets the start view again with the recording paused: `camera fit`, `camera bottom`, `orbit`, `zoom`.
- The ids are the same only when the strokes of Tutorials 6 and 9 are the same. Read the queue again in the recording.
- The line **near a block border** moves the buttons down. Use the control ids, not window points.
- The text of a row has two spaces around the dots: `text:"#3  clump ×3  ·  57.6 µm  ·  0.50"`.
- The view moves with each decision. Set it back before scene 13, and check the place.
- Use a neutral export folder. Keep the project after this tutorial: Tutorial 12 needs it.
