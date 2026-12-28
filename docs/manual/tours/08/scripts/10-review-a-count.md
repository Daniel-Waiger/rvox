# Tutorial 10: Count all scans and review

Length: 3:20 minutes. Data: project `particle_study` after Tutorial 9. Trial tour: `trial/10.tour`.

## What this tutorial shows

Opening card, 8 seconds. The title is the name of the tutorial. The lines are:

- Count the other scans with one click
- Correct the clumps
- Decide about the doubtful objects
- What the review does not show

## Before you start

Do Tutorial 9 first. Classifier version 2 and one count are saved.

## Scenes

Points such as (0.36, 0.32) are fractions of the slice image, or of the 3D view. The captions are final.

| No. | Action | Caption on the screen | Wait until you see | Seconds |
|---|---|---|---|---|
| 1 | Before the recording: tab **Datasets**, section **Project** closed. | One region is counted. Now count the other two with the same classifier and the same limits. | specimen_03: 67. The others: no result. | 8 |
| 2 | Click **Run on all 3...**, then **Run**. Wait 3 s. | Click Run on all, then Run. The program counts one scan after the other and saves each result. | **Counted 2 of 2 scans.** 46 and 66. | 10 |
| 3 | Highlight the line about specimen_05. | The line warns about the grey values of the thin sheet. Tutorial 7 says why. Check this count by eye. | The amber line. | 9 |
| 4 | Click **Close**. Click the tab **3D view**. Close **Count**. Highlight the queue of **Review**. | Back to the first region. Review lists 24 objects that are clumps or are close to a limit. | 24 rows. The first 9 are clumps. | 10 |
| 5 | Click the row **#3 clump ×3**. | Click the first one. The program says that it is a clump of 3 particles. | The object is white. The view moves to it. | 8 |
| 6 | Click the tab **Slice view**. Zoom in at (0.63, 0.07). | Look at it on the slice. It is one large particle, not three. | One white object. | 8 |
| 7 | No action. | Why 3? The program divides the volume by the volume of a typical particle. Our particles have many sizes. | No change. | 10 |
| 8 | Click the tab **3D view**. Click **It is one**. | Click It is one. The program goes to the next object. | 23 rows are left. | 7 |
| 9 | Click **It is one** 6 times, with 1.5 s between. | The next six are large single particles too. Look at each one, then click It is one. | #330 is selected. | 13 |
| 10 | Click **It is 2**. | This one is two particles that touch. Click It is 2. | #752 is selected. | 7 |
| 11 | Click **It is one**. Point at the row **#457 elongated**. | After the last clump comes a long object. It is a real particle with an odd shape. Click It is one. | #457 is selected, then #14. | 10 |
| 12 | Press `A`, click **It is one**, press `A`. | Press A when the program is right. | #11 debris is selected. | 8 |
| 13 | Go through the last 11 rows: `R`, `R`, `A`, `A`, `R`, **It is one**, `R`, **It is one**, `A`, `A`, `A`. | The last rows are small. Press R for a piece of a hair. Click It is one for a small particle that was rejected. | **Nothing to review.** | 18 |
| 14 | Open the section **Count**. Highlight the number. | 53 particles in place of 67. Most of the difference are the clumps. | **53 particles**, **In 1 clump**: 2. | 9 |
| 15 | Click **Save result**. | Click Save result. It stores the number and your decisions. | The mark **R** is green. | 6 |
| 16 | No action. | By place, 40 of the 42 clear particles are now in the count. Two are still missing. | No change. | 8 |
| 17 | Set the start view again. Point at the object near (0.80, 0.38) of the 3D view. | This is one of them. Its shape is long, so a shape limit rejects it, and the program is sure. | A grey object with no colour. | 9 |
| 18 | No action. | So it was never in the review. An empty review does not mean that nothing is missed. | No change. | 9 |
| 19 | Highlight **Export table...**, then **Export object volume...**. | Export table saves one line for each object. Export object volume gives each object its own number. | Both buttons. | 9 |
| 20 | Click the tab **Datasets**. | The other two counts are not reviewed. Their numbers hold clumps too. Review them before you use them. | 53 reviewed, 46 and 66 not yet. | 9 |

## Closing card

7 seconds. Title: "The program counts fast. A person decides about clumps and doubtful objects." Second line: "Next: Tutorial 11, Pick and count by hand"

## Numbers and settings

| What | Value |
|---|---|
| Queue in this order | #3, #8, #21, #33, #123, #140, #187, #330, #752 (clumps); #457, #14, #188, #854, #11, #160, #745, #876, #148, #72, #235, #836, #829, #765, #871 |
| Decisions | #330: 2. One: #3, #8, #21, #33, #123, #140, #187, #752, #457, #188, #72, #836. `A`: #14, #854, #745, #876, #829, #765, #871. `R`: #11, #160, #148, #235 |
| Results that must show | 46 and 66 after the run; 67 before the review, 53 after it |

## Notes for the recorder

- The ids are the same only when the strokes of Tutorials 6 and 9 are the same. Read the queue again in the recording.
- The line **near a block border** moves the buttons down. Use the control ids, not window points.
- The text of a row has two spaces around the dots: `text:"#3  clump ×3  ·  57.6 µm  ·  0.50"`.
- The view moves with each decision. Turn it back before the scene about the missing particle, and check the place.
- Use a neutral export folder.
