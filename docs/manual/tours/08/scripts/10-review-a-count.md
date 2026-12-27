# Tutorial 10: Count all scans and review

Length: 2:49 minutes. Data: project `sphere_study` after Tutorial 9. Trial tour: `trial/10.tour`.

## What this tutorial shows

Opening card, 8 seconds. The title is the name of the tutorial. The lines are:

- Count the other scans with one click
- Look at the objects that the program is not sure about
- Decide about each one and save
- Export the objects

## Before you start

Do Tutorial 9 first. Classifier version 2 is saved.

## Scenes

Points such as (0.36, 0.32) are fractions of the slice image, or of the 3D view. The captions are final.

| No. | Action | Caption on the screen | Wait until you see | Seconds |
|---|---|---|---|---|
| 1 | Before the recording: tab **Datasets**, section **Project** closed. | The classifier learned on the first scan. Now it counts the second scan, where you painted nothing. | Scan 1: count 24. Scan 2: no result. | 9 |
| 2 | Click **Run on all 2...**. | Click Run on all. The start choice is: only scans without a current result. | The window **Run on all scans**. | 8 |
| 3 | Click **Run**. Wait about 5 s. | Click Run. The program counts one scan after the other and saves each result. | **Counted 1 of 1 scan.** Count 14. | 10 |
| 4 | Highlight the count of the second scan. | 14 particles. This scan has 15 added spheres. So one is missing again. | 14. | 7 |
| 5 | Click **Close**. Click specimen_02_spheres in the tree. Click the tab **3D view**. | Open the second scan. Go to the 3D view. | The second specimen with pale blue spheres. | 8 |
| 6 | Close the section **Count**. Highlight the queue of **Review**. | Review lists 7 objects that are close to a limit. The least certain object is first. | 7 rows. | 9 |
| 7 | Click the row **#21 debris 204.8 µm**. | Click the object of 204.8 µm. The program calls it debris, but it has the size of a sphere. | The object is white. The view moves to it. | 10 |
| 8 | Click the tab **Slice view**. Close **Slice view** and **Measure**. | Look at it on the slice. It is round. It is a sphere. | A white disc on slice 91. | 8 |
| 9 | No action. | Why was it rejected? It touches other material, so its shape is less round than the limit. | No change. | 9 |
| 10 | Click the tab **3D view**. Click **It is one**. | Click It is one. Now it counts as one particle. | The queue has 6 rows. The next object is selected. | 7 |
| 11 | Press `R`. | The next object is a thin sheet. Press R to reject it. | #42 is selected. | 7 |
| 12 | Press `A`. | This one is a sphere. Press A to accept it. | 4 rows are left. | 6 |
| 13 | Press `R` four times, with 1.5 s between. | The last four are thin sheets. Look at each one before you press a key. | **Nothing to review.** | 11 |
| 14 | No action. | A wrong key gives a wrong count. Look first, then press. | No change. | 7 |
| 15 | Open the section **Count**. Click **Save result**. | The count is now 15. Click Save result: it stores the number and your decisions. | **15 particles**. The mark **R** is green. | 9 |
| 16 | Highlight **Export table...**. | Export table saves one line for each object: place, diameter, volume, shape and class. | The button. | 8 |
| 17 | Click **Export object volume...**. Highlight **Format**. Click **Choose folder and export...**. Wait 4 s. | Export object volume saves a volume in which each object has its own number. | The status bar: **Object volume exported**. | 12 |
| 18 | Click the tab **Datasets**. | The table now shows 24 and 15. The second count is reviewed. Review the first one too. | 24 not yet, 15 reviewed. | 9 |

## Closing card

7 seconds. Title: "A classifier finds most objects. A person decides about the doubtful ones." Second line: "Next: Tutorial 11, Pick and count objects by hand"

## Numbers and settings

| What | Value |
|---|---|
| Queue in this order | #210, #235, #254, #101, #21, #52, #42 |
| Decisions | #21 **It is one**; #52 `R`; #42 `A`; #210, #235, #254, #101 `R` |
| Results that must show | 14 before the review, 15 after it |

## Notes for the recorder

- After a decision the program selects the next row. After the last row it goes to the first one.
- In a trial, `R` five times rejected #42, a true sphere. The count then was 14.
- The text of a row has two spaces around the dots: `text:"#21  debris  ·  204.8 µm  ·  0.70"`.
- The ids are the same only when the strokes of Tutorial 9 are the same.
- Use a neutral export folder.
